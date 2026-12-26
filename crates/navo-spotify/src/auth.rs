//! OAuth 2.0 Authorization Code + PKCE against accounts.spotify.com, token
//! storage and refresh.

use crate::store::{self, SecretStore};
use navo_core::{Error, Result};
use navo_core::{tr, trf};
use serde::Deserialize;
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;

pub const SCOPES: &str = "user-read-private user-library-read user-library-modify playlist-read-private \
playlist-read-collaborative user-read-playback-state user-modify-playback-state \
user-read-currently-playing streaming";

/// Refresh this long before the access token actually expires.
const EXPIRY_MARGIN_SECS: u64 = 60;

#[derive(Debug, Clone, PartialEq)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// Unix seconds.
    pub expires_at: u64,
}

impl Tokens {
    fn is_fresh(&self, now: u64) -> bool {
        !self.access_token.is_empty() && self.expires_at > now + EXPIRY_MARGIN_SECS
    }
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct TokenError {
    error: String,
    #[serde(default)]
    error_description: Option<String>,
}

pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub struct Auth {
    http: reqwest::Client,
    accounts_base: String,
    client_id: RwLock<Option<String>>,
    store: Arc<dyn SecretStore>,
    /// `None` = not loaded from the store yet. Held across refresh so that
    /// concurrent callers wait for one refresh instead of racing.
    tokens: Mutex<Option<Option<Tokens>>>,
}

impl Auth {
    pub fn new(
        http: reqwest::Client,
        accounts_base: &str,
        client_id: Option<String>,
        store: Arc<dyn SecretStore>,
    ) -> Self {
        Self {
            http,
            accounts_base: accounts_base.trim_end_matches('/').to_string(),
            client_id: RwLock::new(client_id.filter(|c| !c.trim().is_empty())),
            store,
            tokens: Mutex::new(None),
        }
    }

    pub fn client_id(&self) -> Option<String> {
        self.client_id.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn set_client_id(&self, id: Option<String>) {
        *self.client_id.write().unwrap_or_else(|e| e.into_inner()) = id;
    }

    pub fn authorize_url(&self, client_id: &str, redirect_uri: &str, challenge: &str, state: &str) -> String {
        let mut u = match url::Url::parse(&format!("{}/authorize", self.accounts_base)) {
            Ok(u) => u,
            Err(_) => return String::new(),
        };
        u.query_pairs_mut()
            .append_pair("client_id", client_id)
            .append_pair("response_type", "code")
            .append_pair("redirect_uri", redirect_uri)
            .append_pair("code_challenge_method", "S256")
            .append_pair("code_challenge", challenge)
            .append_pair("state", state)
            .append_pair("scope", SCOPES);
        u.into()
    }

    fn load_stored(&self) -> Option<Tokens> {
        let get = |k| self.store.get(k).ok().flatten();
        let refresh_token = get(store::REFRESH_TOKEN);
        let access_token = get(store::ACCESS_TOKEN).unwrap_or_default();
        if refresh_token.is_none() && access_token.is_empty() {
            return None;
        }
        let expires_at = get(store::EXPIRES_AT).and_then(|v| v.parse().ok()).unwrap_or(0);
        Some(Tokens { access_token, refresh_token, expires_at })
    }

    fn persist(&self, t: &Tokens) -> Result<()> {
        if let Some(r) = &t.refresh_token {
            self.store.set(store::REFRESH_TOKEN, r)?;
        }
        self.store.set(store::ACCESS_TOKEN, &t.access_token)?;
        self.store.set(store::EXPIRES_AT, &t.expires_at.to_string())?;
        Ok(())
    }

    /// True when some token is stored (we may still fail to refresh it).
    pub async fn has_tokens(&self) -> bool {
        let mut guard = self.tokens.lock().await;
        if guard.is_none() {
            *guard = Some(self.load_stored());
        }
        matches!(&*guard, Some(Some(_)))
    }

    /// A valid access token, refreshing it when needed.
    pub async fn access_token(&self) -> Result<String> {
        let mut guard = self.tokens.lock().await;
        if guard.is_none() {
            *guard = Some(self.load_stored());
        }
        let Some(Some(current)) = guard.clone() else { return Err(Error::NotLoggedIn) };
        if current.is_fresh(now_secs()) {
            return Ok(current.access_token);
        }
        let new = self.refresh_locked(&current, &mut guard).await?;
        Ok(new.access_token)
    }

    /// Force a refresh (after a 401) unless another caller already refreshed
    /// past `stale_access`.
    pub async fn force_refresh(&self, stale_access: &str) -> Result<String> {
        let mut guard = self.tokens.lock().await;
        if guard.is_none() {
            *guard = Some(self.load_stored());
        }
        let Some(Some(current)) = guard.clone() else { return Err(Error::NotLoggedIn) };
        if current.access_token != stale_access && current.is_fresh(now_secs()) {
            return Ok(current.access_token);
        }
        Ok(self.refresh_locked(&current, &mut guard).await?.access_token)
    }

    async fn refresh_locked(&self, current: &Tokens, slot: &mut Option<Option<Tokens>>) -> Result<Tokens> {
        let Some(refresh) = current.refresh_token.clone() else {
            self.clear_locked(slot);
            return Err(Error::NotLoggedIn);
        };
        let client_id = self.client_id().ok_or_else(|| Error::NeedsSetup(crate::needs_client_id().into()))?;
        let form = [("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", &client_id)];
        match self.token_request(&form).await {
            Ok(mut t) => {
                if t.refresh_token.is_none() {
                    t.refresh_token = Some(refresh);
                }
                self.persist(&t)?;
                *slot = Some(Some(t.clone()));
                tracing::debug!("spotify: access token refreshed");
                Ok(t)
            }
            Err(TokenFailure::InvalidGrant) => {
                tracing::info!("spotify: refresh token rejected (invalid_grant), logging out");
                self.clear_locked(slot);
                Err(Error::NotLoggedIn)
            }
            Err(TokenFailure::Other(e)) => Err(e),
        }
    }

    /// Exchange the authorization code from the redirect.
    pub async fn exchange_code(&self, code: &str, verifier: &str, redirect_uri: &str) -> Result<Tokens> {
        let client_id = self.client_id().ok_or_else(|| Error::NeedsSetup(crate::needs_client_id().into()))?;
        let form = [
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("client_id", &client_id),
            ("code_verifier", verifier),
        ];
        let t = self.token_request(&form).await.map_err(|e| match e {
            TokenFailure::InvalidGrant => Error::api(tr!(
                "код входа устарел, попробуйте ещё раз",
                "the sign-in code expired, try again",
                "kiriş kodi eskirdi, qayta urinib köring"
            )),
            TokenFailure::Other(e) => e,
        })?;
        self.persist(&t)?;
        *self.tokens.lock().await = Some(Some(t.clone()));
        Ok(t)
    }

    async fn token_request(&self, form: &[(&str, &str)]) -> std::result::Result<Tokens, TokenFailure> {
        let resp = self
            .http
            .post(format!("{}/api/token", self.accounts_base))
            .form(form)
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|e| TokenFailure::Other(Error::network(e)))?;
        let status = resp.status();
        let body = resp.text().await.map_err(|e| TokenFailure::Other(Error::network(e)))?;
        if status.is_success() {
            let r: TokenResponse = serde_json::from_str(&body).map_err(|e| {
                TokenFailure::Other(Error::api(trf!(
                    "ответ токена: {e}",
                    "token response: {e}",
                    "token javobi: {e}"
                )))
            })?;
            return Ok(Tokens {
                access_token: r.access_token,
                refresh_token: r.refresh_token.filter(|s| !s.is_empty()),
                expires_at: now_secs() + r.expires_in.unwrap_or(3600),
            });
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(TokenFailure::Other(Error::RateLimited));
        }
        match serde_json::from_str::<TokenError>(&body) {
            Ok(e) if e.error == "invalid_grant" => Err(TokenFailure::InvalidGrant),
            Ok(e) if e.error == "invalid_client" => Err(TokenFailure::Other(Error::NeedsSetup(
                tr!(
                    "Spotify не принял Client ID — проверьте его в настройках",
                    "Spotify rejected the Client ID — check it in the settings",
                    "Spotify Client IDni qabul qilmadi — uni sozlamalarda tekşiring"
                )
                .into(),
            ))),
            Ok(e) => Err(TokenFailure::Other(Error::api(format!(
                "Spotify: {}",
                e.error_description.unwrap_or(e.error)
            )))),
            Err(_) => Err(TokenFailure::Other(Error::api(format!("Spotify: HTTP {status}")))),
        }
    }

    fn clear_locked(&self, slot: &mut Option<Option<Tokens>>) {
        for k in [store::REFRESH_TOKEN, store::ACCESS_TOKEN, store::EXPIRES_AT] {
            if let Err(e) = self.store.delete(k) {
                tracing::warn!("spotify: can't delete {k}: {e}");
            }
        }
        *slot = Some(None);
    }

    pub async fn clear(&self) {
        let mut guard = self.tokens.lock().await;
        self.clear_locked(&mut guard);
    }
}

enum TokenFailure {
    InvalidGrant,
    Other(Error),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MemoryStore;
    use crate::testutil::FakeHttp;

    fn auth(base: &str, store: Arc<MemoryStore>) -> Auth {
        Auth::new(reqwest::Client::new(), base, Some("cid".into()), store)
    }

    #[tokio::test]
    async fn refresh_when_expired_and_keep_old_refresh_token() {
        let srv = FakeHttp::start(vec![(
            200,
            r#"{"access_token":"new","token_type":"Bearer","expires_in":3600,"scope":""}"#.into(),
        )])
        .await;
        let store = Arc::new(MemoryStore::default());
        store.set(store::REFRESH_TOKEN, "r1").unwrap();
        store.set(store::ACCESS_TOKEN, "old").unwrap();
        store.set(store::EXPIRES_AT, "5").unwrap();
        let a = auth(&srv.base, store.clone());
        assert_eq!(a.access_token().await.unwrap(), "new");
        // cached now – no second request
        assert_eq!(a.access_token().await.unwrap(), "new");
        let reqs = srv.requests();
        assert_eq!(reqs.len(), 1);
        assert!(reqs[0].starts_with("POST /api/token"));
        assert!(reqs[0].contains("grant_type=refresh_token"));
        assert!(reqs[0].contains("refresh_token=r1"));
        assert!(reqs[0].contains("client_id=cid"));
        assert_eq!(store.get(store::REFRESH_TOKEN).unwrap().as_deref(), Some("r1"));
        assert_eq!(store.get(store::ACCESS_TOKEN).unwrap().as_deref(), Some("new"));
        let exp: u64 = store.get(store::EXPIRES_AT).unwrap().unwrap().parse().unwrap();
        assert!(exp > now_secs() + 3000);
    }

    #[tokio::test]
    async fn rotated_refresh_token_is_stored() {
        let srv = FakeHttp::start(vec![(
            200,
            r#"{"access_token":"a2","refresh_token":"r2","expires_in":3600}"#.into(),
        )])
        .await;
        let store = Arc::new(MemoryStore::default());
        store.set(store::REFRESH_TOKEN, "r1").unwrap();
        let a = auth(&srv.base, store.clone());
        assert_eq!(a.access_token().await.unwrap(), "a2");
        assert_eq!(store.get(store::REFRESH_TOKEN).unwrap().as_deref(), Some("r2"));
    }

    #[tokio::test]
    async fn invalid_grant_logs_out() {
        let srv = FakeHttp::start(vec![(
            400,
            r#"{"error":"invalid_grant","error_description":"Refresh token revoked"}"#.into(),
        )])
        .await;
        let store = Arc::new(MemoryStore::default());
        store.set(store::REFRESH_TOKEN, "dead").unwrap();
        let a = auth(&srv.base, store.clone());
        assert!(matches!(a.access_token().await, Err(Error::NotLoggedIn)));
        assert_eq!(store.get(store::REFRESH_TOKEN).unwrap(), None);
        assert!(!a.has_tokens().await);
    }

    #[tokio::test]
    async fn server_error_keeps_tokens() {
        let srv = FakeHttp::start(vec![(503, "oops".into())]).await;
        let store = Arc::new(MemoryStore::default());
        store.set(store::REFRESH_TOKEN, "r1").unwrap();
        let a = auth(&srv.base, store.clone());
        assert!(matches!(a.access_token().await, Err(Error::Api(_))));
        assert_eq!(store.get(store::REFRESH_TOKEN).unwrap().as_deref(), Some("r1"));
    }

    #[tokio::test]
    async fn fresh_token_needs_no_request() {
        let store = Arc::new(MemoryStore::default());
        store.set(store::ACCESS_TOKEN, "live").unwrap();
        store.set(store::EXPIRES_AT, &(now_secs() + 1000).to_string()).unwrap();
        let a = auth("http://127.0.0.1:9", store);
        assert_eq!(a.access_token().await.unwrap(), "live");
    }

    #[tokio::test]
    async fn code_exchange() {
        let srv = FakeHttp::start(vec![(
            200,
            r#"{"access_token":"A","refresh_token":"R","expires_in":3600}"#.into(),
        )])
        .await;
        let store = Arc::new(MemoryStore::default());
        let a = auth(&srv.base, store.clone());
        let t = a.exchange_code("the-code", "verif", "http://127.0.0.1:43821/callback").await.unwrap();
        assert_eq!(t.refresh_token.as_deref(), Some("R"));
        let req = &srv.requests()[0];
        assert!(req.contains("grant_type=authorization_code"));
        assert!(req.contains("code_verifier=verif"));
        assert!(req.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A43821%2Fcallback"));
        assert_eq!(store.get(store::REFRESH_TOKEN).unwrap().as_deref(), Some("R"));
    }

    #[test]
    fn authorize_url_has_pkce_params() {
        let a = auth("https://accounts.spotify.com", Arc::new(MemoryStore::default()));
        let u = a.authorize_url("cid", "http://127.0.0.1:43821/callback", "chal", "st");
        let parsed = url::Url::parse(&u).unwrap();
        let q: std::collections::HashMap<_, _> = parsed.query_pairs().into_owned().collect();
        assert_eq!(parsed.path(), "/authorize");
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["code_challenge"], "chal");
        assert_eq!(q["response_type"], "code");
        assert_eq!(q["state"], "st");
        assert!(q["scope"].contains("user-library-modify"));
        assert!(q["scope"].contains("streaming"));
    }
}
