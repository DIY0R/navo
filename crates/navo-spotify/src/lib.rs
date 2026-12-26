//! Spotify provider for navo.
//!
//! * Catalog, library and login go through the Spotify Web API (Authorization
//!   Code + PKCE with the user's own Client ID, development-mode limits).
//! * Playback uses either **Spotify Soloist** (official headless Connect
//!   player, spawned by navo) or **Spotify Connect** (remote-controlling the
//!   official Spotify app). See `NOTES.md`.
//! * Lyrics come from LRCLIB ([`lrclib`]).

pub mod api;
#[cfg(test)]
mod api_tests;
pub mod auth;
pub mod callback;
pub mod connect;
pub mod dto;
pub mod lrclib;
pub mod pkce;
pub mod soloist;
pub mod store;
#[cfg(test)]
mod testutil;

use api::WebApi;
use async_trait::async_trait;
use auth::Auth;
use callback::{CallbackResult, CallbackServer};
use navo_core::config::{Config, SpotifyEngine};
use navo_core::{
    AuthState, Capabilities, Error, LoginFlow, LoginPoll, Lyrics, PlaybackSource, Playlist, Provider,
    ProviderKind, Quality, Result, SearchResults, SetupField, Track, UserProfile,
};
use navo_core::{tr, trf};
use soloist::{SoloistManager, SoloistSettings};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use store::SecretStore;

pub use soloist::SoloistStatus;

/// What a Spotify sign-in without a Client ID asks for.
pub(crate) fn needs_client_id() -> &'static str {
    tr!(
        "создайте приложение на developer.spotify.com/dashboard и введите его Client ID",
        "create an app at developer.spotify.com/dashboard and enter its Client ID",
        "developer.spotify.com/dashboard da ilova yarating va uning Client ID sini kiriting"
    )
}
const ACCOUNTS_BASE: &str = "https://accounts.spotify.com";
const LOGIN_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Albums scanned for "artist tracks" (top-tracks was removed in 2026).
const ARTIST_ALBUMS_SCANNED: usize = 5;
const ARTIST_TRACKS_MAX: usize = 50;

struct LoginSession {
    server: CallbackServer,
    verifier: String,
    started: Instant,
}

/// Overrides for tests; production code uses [`SpotifyProvider::new`].
#[doc(hidden)]
pub struct Options {
    pub accounts_base: String,
    pub api_base: String,
    pub store: Arc<dyn SecretStore>,
    /// `None` = navo's default `config.toml`.
    pub config_path: Option<PathBuf>,
    pub soloist: SoloistSettings,
}

pub struct SpotifyProvider {
    engine: SpotifyEngine,
    redirect_port: u16,
    config_path: Option<PathBuf>,
    store: Arc<dyn SecretStore>,
    auth: Arc<Auth>,
    api: Arc<WebApi>,
    lrclib: lrclib::LrcLib,
    soloist: Arc<SoloistManager>,
    login: tokio::sync::Mutex<Option<LoginSession>>,
    profile: Mutex<Option<UserProfile>>,
    user_id: RwLock<Option<String>>,
}

fn http_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(navo_core::USER_AGENT)
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| Error::other(trf!("HTTP-клиент: {e}", "HTTP client: {e}", "HTTP mijoz: {e}")))
}

impl SpotifyProvider {
    pub fn new(config: &Config) -> Result<Arc<Self>> {
        let dir = navo_core::paths::provider_dir(ProviderKind::Spotify).join("soloist");
        let soloist = SoloistSettings {
            configured_path: config.spotify.soloist_path.clone(),
            default_dir: dir.clone(),
            data_dir: dir.join("data"),
            cache_dir: navo_core::paths::cache_dir().join("soloist"),
            device_name: config.spotify.device_name.clone(),
            initial_volume: Some((config.volume.clamp(0.0, 1.0) * 100.0).round() as u8),
        };
        Self::with_options(
            config,
            Options {
                accounts_base: ACCOUNTS_BASE.into(),
                api_base: api::DEFAULT_API_BASE.into(),
                store: Arc::new(store::SystemStore),
                config_path: None,
                soloist,
            },
        )
    }

    #[doc(hidden)]
    pub fn with_options(config: &Config, o: Options) -> Result<Arc<Self>> {
        let http = http_client()?;
        let auth = Arc::new(Auth::new(
            http.clone(),
            &o.accounts_base,
            config.spotify.client_id.clone(),
            o.store.clone(),
        ));
        let api = Arc::new(WebApi::new(http.clone(), &o.api_base, auth.clone()));
        Ok(Arc::new(Self {
            engine: config.spotify.engine,
            redirect_port: config.spotify.redirect_port,
            config_path: o.config_path,
            soloist: SoloistManager::new(o.soloist, o.store.clone()),
            store: o.store,
            auth,
            api,
            lrclib: lrclib::LrcLib::new(http),
            login: tokio::sync::Mutex::new(None),
            profile: Mutex::new(None),
            user_id: RwLock::new(None),
        }))
    }

    /// For the UI / `navo doctor`.
    pub fn soloist_status(&self) -> SoloistStatus {
        self.soloist.status()
    }

    pub fn engine(&self) -> SpotifyEngine {
        self.engine
    }

    /// Start Soloist (if needed) and wait until the user picks the device in
    /// an official Spotify app on the same network.
    pub async fn soloist_wait_paired(&self, timeout: Duration) -> Result<()> {
        self.soloist.wait_paired(timeout).await
    }

    /// Stop Soloist and release the Connect device. Call on exit.
    pub async fn shutdown(&self) {
        self.cancel_login().await;
        self.soloist.shutdown().await;
    }

    fn load_config(&self) -> Result<Config> {
        match &self.config_path {
            Some(p) => Config::load_from(p),
            None => Config::load(),
        }
    }

    fn save_config(&self, c: &Config) -> Result<()> {
        match &self.config_path {
            Some(p) => c.save_to(p),
            None => c.save(),
        }
    }

    fn cached_profile(&self) -> Option<UserProfile> {
        self.profile.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn remember(&self, me: &dto::Me) -> UserProfile {
        let p = me.to_profile();
        *self.profile.lock().unwrap_or_else(|e| e.into_inner()) = Some(p.clone());
        *self.user_id.write().unwrap_or_else(|e| e.into_inner()) = me.id.clone();
        p
    }

    async fn my_id(&self) -> Option<String> {
        if let Some(id) = self.user_id.read().unwrap_or_else(|e| e.into_inner()).clone() {
            return Some(id);
        }
        match self.api.me().await {
            Ok(me) => {
                self.remember(&me);
                me.id
            }
            Err(e) => {
                tracing::debug!("spotify: /me failed: {e}");
                None
            }
        }
    }

    fn require_client_id(&self) -> Result<String> {
        self.auth.client_id().ok_or_else(|| Error::NeedsSetup(needs_client_id().into()))
    }

    fn mask(secret: &str) -> String {
        let tail: String = secret.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
        format!("••••{tail}")
    }
}

fn valid_client_id(id: &str) -> bool {
    (16..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric())
}

#[async_trait]
impl Provider for SpotifyProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Spotify
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            wave: false,
            lyrics: true,
            likes: true,
            lossless: true,
            search_limit: api::SEARCH_LIMIT,
        }
    }

    async fn auth_state(&self) -> AuthState {
        if self.auth.client_id().is_none() {
            return AuthState::NeedsSetup { message: needs_client_id().into() };
        }
        if !self.auth.has_tokens().await {
            return AuthState::LoggedOut;
        }
        if let Some(p) = self.cached_profile() {
            return AuthState::LoggedIn(p);
        }
        match self.api.me().await {
            Ok(me) => AuthState::LoggedIn(self.remember(&me)),
            Err(Error::NotLoggedIn) => AuthState::LoggedOut,
            Err(Error::NeedsSetup(message)) => AuthState::NeedsSetup { message },
            Err(e) => {
                // offline: tokens exist, show a placeholder until the network is back
                tracing::debug!("spotify: /me failed: {e}");
                AuthState::LoggedIn(UserProfile {
                    display_name: "Spotify".into(),
                    login: None,
                    subscription: None,
                    avatar_url: None,
                })
            }
        }
    }

    fn setup_fields(&self) -> Vec<SetupField> {
        let (exe, _) = self.soloist.exe();
        let configured_path = self.load_config().ok().and_then(|c| c.spotify.soloist_path);
        let key = self.store.get(store::SOLOIST_KEY).ok().flatten().filter(|k| !k.is_empty());
        vec![
            SetupField {
                key: "client_id".into(),
                label: "Client ID".into(),
                help: trf!("Создайте приложение на https://developer.spotify.com/dashboard (API: Web API, \
                     Redirect URI: http://127.0.0.1:{}/callback) и вставьте его Client ID", "Create an app at https://developer.spotify.com/dashboard (API: Web API, \
                     Redirect URI: http://127.0.0.1:{}/callback) and paste its Client ID", "https://developer.spotify.com/dashboard da ilova yarating (API: Web API, \
                     Redirect URI: http://127.0.0.1:{}/callback) va uning Client ID sini qöying",
                    self.redirect_port
                ),
                secret: false,
                optional: false,
                current: self.auth.client_id(),
            },
            SetupField {
                key: "soloist_key".into(),
                label: tr!("API-ключ Soloist", "Soloist API key", "Soloist API kaliti").into(),
                help: tr!("Ключ для Spotify Soloist из https://developer.spotify.com/dashboard (нужен Premium). \
                       Не нужен в режиме Connect.", "The key for Spotify Soloist from https://developer.spotify.com/dashboard (needs Premium). \
                       Not needed in Connect mode.", "https://developer.spotify.com/dashboard dan Spotify Soloist kaliti (Premium kerak). \
                       Connect rejimida kerak emas.")
                    .into(),
                secret: true,
                optional: self.engine == SpotifyEngine::Connect,
                current: key.as_deref().map(Self::mask),
            },
            SetupField {
                key: "soloist_path".into(),
                label: trf!("Путь к {}", "Path to {}", "{} yöli", soloist::process::exe_name()),
                help: match soloist::process::platform_note() {
                    Some(note) => note.to_string(),
                    None => trf!("Скачайте Soloist ({}): {}. Пусто — искать {}", "Download Soloist ({}): {}. Empty: look for {}", "Soloistni yuklab oling ({}): {}. Böş bölsa, {} qidiriladi",
                        soloist::process::download_asset().unwrap_or(tr!("архив для вашей системы", "the archive for your system", "tizimingiz uçun arxiv")),
                        soloist::process::DOWNLOAD_PAGE,
                        exe.display()
                    ),
                },
                secret: false,
                optional: true,
                current: configured_path.map(|p| p.display().to_string()),
            },
        ]
    }

    async fn apply_setup(&self, values: Vec<(String, String)>) -> Result<()> {
        let mut config = self.load_config()?;
        let mut config_changed = false;
        for (key, value) in values {
            let value = value.trim().to_string();
            match key.as_str() {
                "client_id" => {
                    if value.is_empty() {
                        if self.auth.client_id().is_none() {
                            return Err(Error::NeedsSetup(
                                tr!("Client ID обязателен", "a Client ID is required", "Client ID majburiy")
                                    .into(),
                            ));
                        }
                        continue;
                    }
                    if !valid_client_id(&value) {
                        return Err(Error::NeedsSetup(
                            tr!(
                                "Client ID — это 32 латинские буквы и цифры",
                                "a Client ID is 32 Latin letters and digits",
                                "Client ID — 32 ta lotin harfi va raqam"
                            )
                            .into(),
                        ));
                    }
                    if self.auth.client_id().as_deref() != Some(value.as_str()) {
                        // tokens belong to the previous app
                        self.auth.clear().await;
                        *self.profile.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        self.auth.set_client_id(Some(value.clone()));
                    }
                    config.spotify.client_id = Some(value);
                    config_changed = true;
                }
                "soloist_key" => {
                    // empty = keep the stored key (the form only shows a mask)
                    if !value.is_empty() && !value.starts_with("••••") {
                        self.store.set(store::SOLOIST_KEY, &value)?;
                    }
                }
                "soloist_path" => {
                    let path = (!value.is_empty()).then(|| PathBuf::from(value.trim_matches('"')));
                    self.soloist.set_configured_path(path.clone());
                    config.spotify.soloist_path = path;
                    config_changed = true;
                }
                other => tracing::debug!("spotify: unknown setup field {other}"),
            }
        }
        if config_changed {
            self.save_config(&config)?;
        }
        Ok(())
    }

    async fn begin_login(&self) -> Result<LoginFlow> {
        let client_id = self.require_client_id()?;
        let mut login = self.login.lock().await;
        *login = None; // drop a previous listener first so the port is free
        let pkce = pkce::Pkce::generate();
        let state = pkce::random_token(16);
        let server = CallbackServer::start(self.redirect_port, state.clone()).await?;
        let url = self.auth.authorize_url(&client_id, &server.redirect_uri, &pkce.challenge, &state);
        let hint = trf!(
            "Войдите в Spotify в браузере и разрешите доступ. В настройках приложения должен быть Redirect URI {}",
            "Sign in to Spotify in the browser and allow access. The app's settings must list the Redirect URI {}",
            "Brauzerda Spotifyga kiring va ruxsat bering. Ilova sozlamalarida Redirect URI {} bölişi kerak",
            server.redirect_uri
        );
        *login = Some(LoginSession { server, verifier: pkce.verifier, started: Instant::now() });
        Ok(LoginFlow::Browser { url, hint: Some(hint) })
    }

    async fn poll_login(&self) -> Result<LoginPoll> {
        let mut login = self.login.lock().await;
        let Some(session) = login.as_mut() else { return Ok(LoginPoll::Expired) };
        if session.started.elapsed() > LOGIN_TIMEOUT {
            *login = None;
            return Ok(LoginPoll::Expired);
        }
        let result = match session.server.rx.try_recv() {
            Ok(r) => r,
            Err(tokio::sync::oneshot::error::TryRecvError::Empty) => return Ok(LoginPoll::Pending),
            Err(tokio::sync::oneshot::error::TryRecvError::Closed) => {
                *login = None;
                return Ok(LoginPoll::Expired);
            }
        };
        let Some(session) = login.take() else { return Ok(LoginPoll::Expired) };
        drop(login);
        match result {
            CallbackResult::Denied(reason) => Ok(LoginPoll::Denied(match reason.as_str() {
                "access_denied" => tr!("доступ не разрешён", "access not allowed", "ruxsat berilmadi").into(),
                other => other.to_string(),
            })),
            CallbackResult::Code(code) => {
                self.auth.exchange_code(&code, &session.verifier, &session.server.redirect_uri).await?;
                let profile = match self.api.me().await {
                    Ok(me) => self.remember(&me),
                    Err(e) => {
                        tracing::warn!("spotify: /me after login failed: {e}");
                        UserProfile {
                            display_name: "Spotify".into(),
                            login: None,
                            subscription: None,
                            avatar_url: None,
                        }
                    }
                };
                Ok(LoginPoll::Done(profile))
            }
        }
    }

    async fn cancel_login(&self) {
        *self.login.lock().await = None;
    }

    async fn logout(&self) -> Result<()> {
        self.cancel_login().await;
        self.auth.clear().await;
        *self.profile.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *self.user_id.write().unwrap_or_else(|e| e.into_inner()) = None;
        Ok(())
    }

    async fn search(&self, query: &str) -> Result<SearchResults> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(SearchResults::default());
        }
        let r = self.api.search(q).await?;
        let my_id = self.user_id.read().unwrap_or_else(|e| e.into_inner()).clone();
        Ok(SearchResults {
            tracks: r
                .tracks
                .map(|p| p.items.iter().filter_map(|t| t.to_model(None)).collect())
                .unwrap_or_default(),
            albums: r
                .albums
                .map(|p| p.items.iter().filter_map(|a| a.to_model()).collect())
                .unwrap_or_default(),
            artists: r
                .artists
                .map(|p| p.items.iter().filter_map(|a| a.to_model()).collect())
                .unwrap_or_default(),
            playlists: r
                .playlists
                .map(|p| p.items.iter().filter_map(|pl| pl.to_model(my_id.as_deref())).collect())
                .unwrap_or_default(),
        })
    }

    async fn liked_tracks(&self) -> Result<Vec<Track>> {
        self.api.saved_tracks().await
    }

    async fn playlists(&self) -> Result<Vec<Playlist>> {
        let my_id = self.my_id().await;
        let raw = self.api.my_playlists().await?;
        Ok(raw.iter().filter_map(|p| p.to_model(my_id.as_deref())).collect())
    }

    async fn playlist_tracks(&self, playlist: &Playlist) -> Result<Vec<Track>> {
        if !playlist.tracks_available {
            return Err(Error::api(tr!(
                "Spotify показывает треки только ваших собственных плейлистов",
                "Spotify shows the tracks of your own playlists only",
                "Spotify faqat öz pleylistlaringizdagi treklarni körsatadi"
            )));
        }
        self.api.playlist_items(&playlist.id).await
    }

    async fn album_tracks(&self, album_id: &str) -> Result<Vec<Track>> {
        self.api.album_tracks(album_id).await
    }

    /// `GET /artists/{id}/top-tracks` is gone (Feb 2026): take the tracks of
    /// the artist's latest albums / singles instead.
    async fn artist_tracks(&self, artist_id: &str) -> Result<Vec<Track>> {
        let albums = self.api.artist_albums(artist_id).await?;
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for album in albums.iter().filter_map(|a| a.id.as_deref()).take(ARTIST_ALBUMS_SCANNED) {
            let tracks = match self.api.album_tracks(album).await {
                Ok(t) => t,
                Err(e) if e.is_transient() && !out.is_empty() => break,
                Err(e) => return Err(e),
            };
            for t in tracks {
                if t.artists.iter().any(|a| a.id == artist_id) && seen.insert(t.title.to_lowercase()) {
                    out.push(t);
                }
            }
            if out.len() >= ARTIST_TRACKS_MAX {
                break;
            }
        }
        out.truncate(ARTIST_TRACKS_MAX);
        Ok(out)
    }

    async fn set_liked(&self, track: &Track, liked: bool) -> Result<()> {
        let uri = track
            .extra
            .clone()
            .filter(|u| u.starts_with("spotify:"))
            .unwrap_or_else(|| format!("spotify:track:{}", track.id));
        self.api.set_saved(&uri, liked).await
    }

    async fn lyrics(&self, track: &Track) -> Result<Option<Lyrics>> {
        let artist = track.artists.first().map(|a| a.name.as_str()).unwrap_or_default();
        let q = lrclib::LyricsQuery {
            track_name: &track.title,
            artist_name: artist,
            album_name: track.album.as_ref().map(|a| a.title.as_str()),
            duration: Some(track.duration()).filter(|d| !d.is_zero()),
        };
        self.lrclib.get(&q).await
    }

    async fn open(&self, track: &Track, _quality: Quality) -> Result<PlaybackSource> {
        if !track.available {
            return Err(Error::Unavailable);
        }
        let uri = format!("spotify:track:{}", track.id);
        match self.engine {
            SpotifyEngine::Soloist => {
                self.soloist.ensure_ready().await?;
                Ok(PlaybackSource::External(Arc::new(self.soloist.playback(uri))))
            }
            SpotifyEngine::Connect => {
                self.auth.access_token().await?;
                Ok(PlaybackSource::External(Arc::new(connect::ConnectPlayback::new(
                    self.api.clone(),
                    track.id.clone(),
                    uri,
                    track.duration_ms,
                ))))
            }
        }
    }
}
