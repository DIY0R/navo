//! HTTP layer: headers, `result` envelope, error mapping, token storage and
//! refresh-on-401.

use crate::api::TokenDto;
use navo_core::{Error, Result, secrets};
use navo_core::{tr, trf};
use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::sync::RwLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const API_BASE: &str = "https://api.music.yandex.net";
pub const OAUTH_BASE: &str = "https://oauth.yandex.ru";
/// Default client header (MarshalX uses the Android client for everything but
/// `get-file-info`).
pub const ANDROID_CLIENT: &str = "YandexMusicAndroid/24023621";
/// Client header the desktop signing key is bound to.
pub const DESKTOP_CLIENT: &str = "YandexMusicDesktopAppWindows/5.95.0";
pub const CLIENT_ID: &str = "23cabbbdc6cd418abb4b39c32c41195d";
pub const CLIENT_SECRET: &str = "53bc75238f0c4d08a118e51fe9203300";

pub const KEY_TOKEN: &str = "yandex.token";
pub const KEY_REFRESH: &str = "yandex.refresh_token";
pub const KEY_EXPIRES: &str = "yandex.expires_at";
pub const KEY_DEVICE: &str = "yandex.device_id";

pub fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tokens {
    pub access: String,
    pub refresh: Option<String>,
    /// Unix seconds.
    pub expires_at: Option<u64>,
}

impl Tokens {
    pub fn from_dto(dto: TokenDto) -> Option<Self> {
        Some(Self {
            access: dto.access_token.filter(|t| !t.is_empty())?,
            refresh: dto.refresh_token.filter(|t| !t.is_empty()),
            expires_at: dto.expires_in.map(|s| unix_now() + s),
        })
    }
    /// Expired or expiring within a day.
    pub fn needs_refresh(&self) -> bool {
        self.refresh.is_some() && self.expires_at.is_some_and(|e| unix_now() + 86_400 >= e)
    }
}

/// An API request.
pub struct Req {
    method: Method,
    url: String,
    query: Vec<(&'static str, String)>,
    form: Option<Vec<(&'static str, String)>>,
    json: Option<Value>,
    client_header: &'static str,
}

impl Req {
    fn new(method: Method, path: &str) -> Self {
        let url = if path.starts_with("http") { path.to_string() } else { format!("{API_BASE}{path}") };
        Self { method, url, query: Vec::new(), form: None, json: None, client_header: ANDROID_CLIENT }
    }
    pub fn get(path: &str) -> Self {
        Self::new(Method::GET, path)
    }
    pub fn post(path: &str) -> Self {
        Self::new(Method::POST, path)
    }
    pub fn query(mut self, k: &'static str, v: impl ToString) -> Self {
        self.query.push((k, v.to_string()));
        self
    }
    pub fn form(mut self, k: &'static str, v: impl ToString) -> Self {
        self.form.get_or_insert_with(Vec::new).push((k, v.to_string()));
        self
    }
    pub fn json(mut self, v: Value) -> Self {
        self.json = Some(v);
        self
    }
    pub fn client_header(mut self, h: &'static str) -> Self {
        self.client_header = h;
        self
    }
}

pub struct Client {
    pub(crate) http: reqwest::Client,
    /// No overall timeout – for long audio downloads.
    pub(crate) stream_http: reqwest::Client,
    language: &'static str,
    persist: bool,
    tokens: RwLock<Option<Tokens>>,
    refresh_lock: tokio::sync::Mutex<()>,
    pub(crate) device_id: String,
}

fn rlock<T>(l: &RwLock<T>) -> std::sync::RwLockReadGuard<'_, T> {
    l.read().unwrap_or_else(|e| e.into_inner())
}
fn wlock<T>(l: &RwLock<T>) -> std::sync::RwLockWriteGuard<'_, T> {
    l.write().unwrap_or_else(|e| e.into_inner())
}

pub fn net_err(e: reqwest::Error) -> Error {
    if e.is_timeout() {
        Error::network(tr!("превышено время ожидания", "timed out", "kutiş vaqti tugadi"))
    } else if e.is_connect() {
        Error::network(tr!(
            "нет соединения с сервером",
            "no connection to the server",
            "server bilan aloqa yöq"
        ))
    } else {
        Error::network(e.without_url())
    }
}

/// Best user-facing message from an error body.
fn error_message(v: &Value) -> Option<String> {
    for root in [&v["error"], &v["result"], v] {
        if let Some(m) = root.get("message").and_then(Value::as_str).filter(|m| !m.is_empty()) {
            return Some(m.to_string());
        }
        if let Some(m) = root.get("name").and_then(Value::as_str).filter(|m| !m.is_empty()) {
            return Some(m.to_string());
        }
    }
    v["error"].as_str().map(str::to_string)
}

pub fn map_status(status: StatusCode, body: &Value) -> Error {
    let msg = error_message(body).unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
    match status.as_u16() {
        401 => Error::NotLoggedIn,
        403 => {
            Error::Api(trf!("доступ запрещён ({msg})", "access denied ({msg})", "kiriş taqiqlangan ({msg})"))
        }
        404 => Error::NotFound,
        429 => Error::RateLimited,
        _ => Error::Api(msg),
    }
}

impl Client {
    pub fn new(
        language: &'static str,
        persist: bool,
        tokens: Option<Tokens>,
        device_id: String,
    ) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(navo_core::USER_AGENT)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| Error::other(trf!("HTTP клиент: {e}", "HTTP client: {e}", "HTTP mijoz: {e}")))?;
        let stream_http = reqwest::Client::builder()
            .user_agent(navo_core::USER_AGENT)
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| Error::other(trf!("HTTP клиент: {e}", "HTTP client: {e}", "HTTP mijoz: {e}")))?;
        Ok(Self {
            http,
            stream_http,
            language,
            persist,
            tokens: RwLock::new(tokens),
            refresh_lock: tokio::sync::Mutex::new(()),
            device_id,
        })
    }

    pub fn tokens(&self) -> Option<Tokens> {
        rlock(&self.tokens).clone()
    }
    pub fn has_token(&self) -> bool {
        rlock(&self.tokens).is_some()
    }

    /// Replace (or clear) the tokens and persist them.
    pub fn set_tokens(&self, tokens: Option<Tokens>) {
        *wlock(&self.tokens) = tokens.clone();
        if !self.persist {
            return;
        }
        let res = match &tokens {
            Some(t) => secrets::set(KEY_TOKEN, &t.access)
                .and_then(|_| match &t.refresh {
                    Some(r) => secrets::set(KEY_REFRESH, r),
                    None => secrets::delete(KEY_REFRESH),
                })
                .and_then(|_| match t.expires_at {
                    Some(e) => secrets::set(KEY_EXPIRES, &e.to_string()),
                    None => secrets::delete(KEY_EXPIRES),
                }),
            None => secrets::delete(KEY_TOKEN)
                .and_then(|_| secrets::delete(KEY_REFRESH))
                .and_then(|_| secrets::delete(KEY_EXPIRES)),
        };
        if let Err(e) = res {
            tracing::warn!("yandex: failed to persist tokens: {e}");
        }
    }

    /// Exchange the refresh token. Returns `Ok(true)` when new tokens were
    /// stored. `stale` is the access token that failed (avoids refreshing twice
    /// when several requests hit 401 at once).
    pub async fn refresh(&self, stale: Option<&str>) -> Result<bool> {
        let _guard = self.refresh_lock.lock().await;
        let Some(current) = self.tokens() else { return Ok(false) };
        if stale.is_some_and(|s| s != current.access) {
            return Ok(true); // someone else refreshed already
        }
        let Some(refresh) = current.refresh.clone() else { return Ok(false) };
        let resp = self
            .http
            .post(format!("{OAUTH_BASE}/token"))
            .form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh.as_str()),
                ("client_id", CLIENT_ID),
                ("client_secret", CLIENT_SECRET),
            ])
            .send()
            .await
            .map_err(net_err)?;
        let status = resp.status();
        let dto: TokenDto = resp.json().await.unwrap_or_default();
        if status.as_u16() == 429 {
            return Err(Error::RateLimited);
        }
        match Tokens::from_dto(dto.clone()) {
            Some(mut t) if status.is_success() => {
                if t.refresh.is_none() {
                    t.refresh = Some(refresh);
                }
                tracing::info!("yandex: token refreshed");
                self.set_tokens(Some(t));
                Ok(true)
            }
            _ => {
                tracing::warn!("yandex: token refresh failed: {status} {:?}", dto.error);
                Ok(false)
            }
        }
    }

    fn build(&self, req: &Req, token: Option<&str>) -> reqwest::RequestBuilder {
        let mut b = self
            .http
            .request(req.method.clone(), &req.url)
            .header("X-Yandex-Music-Client", req.client_header)
            .header("Accept-Language", self.language);
        if let Some(t) = token {
            b = b.header("Authorization", format!("OAuth {t}"));
        }
        if !req.query.is_empty() {
            b = b.query(&req.query);
        }
        if let Some(f) = &req.form {
            b = b.form(f);
        } else if let Some(j) = &req.json {
            b = b.json(j);
        }
        b
    }

    /// Send and return the `result` field.
    pub async fn send_value(&self, req: Req) -> Result<Value> {
        self.send_with_token(req, None).await
    }

    /// Like [`Client::send_value`] but with an explicit token (setup validation).
    pub async fn send_with_token(&self, req: Req, explicit: Option<&str>) -> Result<Value> {
        let mut refreshed = false;
        loop {
            let token = match explicit {
                Some(t) => Some(t.to_string()),
                None => self.tokens().map(|t| t.access),
            };
            let resp = self.build(&req, token.as_deref()).send().await.map_err(net_err)?;
            let status = resp.status();
            let bytes = resp.bytes().await.map_err(net_err)?;
            let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            if status.is_success() {
                return Ok(match body {
                    Value::Object(mut m) if m.contains_key("result") => {
                        m.remove("result").unwrap_or(Value::Null)
                    }
                    other => other,
                });
            }
            if status == StatusCode::UNAUTHORIZED && explicit.is_none() && token.is_some() && !refreshed {
                refreshed = true;
                if self.refresh(token.as_deref()).await.unwrap_or(false) {
                    continue;
                }
            }
            tracing::debug!("yandex: {} {} -> {status}", req.method, req.url);
            return Err(map_status(status, &body));
        }
    }

    pub async fn send<T: DeserializeOwned>(&self, req: Req) -> Result<T> {
        let v = self.send_value(req).await?;
        serde_json::from_value(v).map_err(|e| {
            tracing::warn!("yandex: unexpected response shape: {e}");
            Error::api(tr!(
                "неожиданный ответ сервера",
                "unexpected server response",
                "serverning kutilmagan javobi"
            ))
        })
    }

    /// Plain GET of an absolute URL (lyrics files, legacy XML); returns text.
    pub async fn get_text(&self, url: &str) -> Result<String> {
        let resp = self.http.get(url).send().await.map_err(net_err)?;
        let status = resp.status();
        if !status.is_success() {
            return Err(map_status(status, &Value::Null));
        }
        resp.text().await.map_err(net_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn status_mapping() {
        assert!(matches!(map_status(StatusCode::UNAUTHORIZED, &Value::Null), Error::NotLoggedIn));
        assert!(matches!(map_status(StatusCode::TOO_MANY_REQUESTS, &Value::Null), Error::RateLimited));
        assert!(matches!(map_status(StatusCode::NOT_FOUND, &Value::Null), Error::NotFound));
        let e = map_status(
            StatusCode::FORBIDDEN,
            &json!({"result": {"name": "track-download-info-error", "message": "not-allowed"}}),
        );
        assert!(e.to_string().contains("not-allowed"));
        let e = map_status(StatusCode::BAD_REQUEST, &json!({"error": {"name": "validate", "message": ""}}));
        assert!(e.to_string().contains("validate"));
    }

    #[test]
    fn token_expiry() {
        let t = Tokens { access: "a".into(), refresh: Some("r".into()), expires_at: Some(unix_now() + 100) };
        assert!(t.needs_refresh());
        let t = Tokens { expires_at: Some(unix_now() + 30 * 86_400), ..t };
        assert!(!t.needs_refresh());
        let t = Tokens { refresh: None, expires_at: Some(0), ..t };
        assert!(!t.needs_refresh());
        assert!(Tokens::from_dto(TokenDto::default()).is_none());
    }
}
