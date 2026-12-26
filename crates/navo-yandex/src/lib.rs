//! Yandex Music provider for navo.
//!
//! ```ignore
//! let provider = navo_yandex::YandexProvider::new(&config)?;
//! ```
//!
//! Login uses the OAuth device-code flow (or a pasted token via
//! [`Provider::apply_setup`]); tokens live in [`navo_core::secrets`] under
//! `yandex.token`, `yandex.refresh_token`, `yandex.expires_at`, and the device
//! id under `yandex.device_id`.

mod api;
mod auth;
mod client;
mod convert;
mod lyrics;
mod stream;
mod time;
mod wave;

use async_trait::async_trait;
use client::{Client, KEY_DEVICE, KEY_EXPIRES, KEY_REFRESH, KEY_TOKEN, Req, Tokens};
use navo_core::config::{Config, Language};
use navo_core::tr;
use navo_core::{
    AuthState, Capabilities, Error, LoginFlow, LoginPoll, Lyrics, PlayReport, PlaybackSource, Playlist,
    Provider, ProviderKind, Quality, Result, SearchResults, SetupField, Track, UserProfile, WaveFeedback,
    secrets,
};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

fn take<T>(v: Option<api::SearchBlock<T>>) -> Vec<T> {
    v.map(|b| b.results).unwrap_or_default().into_iter().take(SEARCH_LIMIT).collect()
}

/// Max results per type in search.
const SEARCH_LIMIT: usize = 20;
/// `/tracks` batch size.
const TRACKS_BATCH: usize = 100;
/// How many recent tracks are sent as the rotor queue.
const WAVE_QUEUE: usize = 20;

#[derive(Debug, Clone)]
struct Account {
    uid: String,
    profile: UserProfile,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The Yandex Music [`Provider`].
pub struct YandexProvider {
    client: Client,
    account: Mutex<Option<Account>>,
    login: Mutex<Option<auth::PendingLogin>>,
    wave: tokio::sync::Mutex<Option<wave::WaveSession>>,
    /// Ids of liked tracks, once known.
    likes: Mutex<Option<HashSet<String>>>,
    /// Liked tracks already fetched, by track id: re-reading the likes only
    /// fetches the new ones.
    liked_cache: Mutex<HashMap<String, Track>>,
}

impl YandexProvider {
    /// Create the provider, loading tokens from the secret store.
    pub fn new(config: &Config) -> Result<Arc<Self>> {
        let read = |key: &str| match secrets::get(key) {
            Ok(v) => v.filter(|v| !v.is_empty()),
            Err(e) => {
                tracing::warn!("yandex: can't read secret {key}: {e}");
                None
            }
        };
        let tokens = read(KEY_TOKEN).map(|access| Tokens {
            access,
            refresh: read(KEY_REFRESH),
            expires_at: read(KEY_EXPIRES).and_then(|e| e.parse().ok()),
        });
        let device_id = match read(KEY_DEVICE) {
            Some(id) => id,
            None => {
                let id = auth::random_hex(16);
                if let Err(e) = secrets::set(KEY_DEVICE, &id) {
                    tracing::warn!("yandex: can't store device id: {e}");
                }
                id
            }
        };
        Self::build(config, true, tokens, device_id)
    }

    /// A provider that never touches the secret store – for tests, examples
    /// and tools. `token` is an OAuth token (None = anonymous).
    pub fn with_token(config: &Config, token: Option<String>) -> Result<Arc<Self>> {
        let tokens =
            token.filter(|t| !t.is_empty()).map(|access| Tokens { access, refresh: None, expires_at: None });
        Self::build(config, false, tokens, auth::random_hex(16))
    }

    fn build(config: &Config, persist: bool, tokens: Option<Tokens>, device_id: String) -> Result<Arc<Self>> {
        let lang = match config.language {
            Language::Ru => "ru",
            Language::En => "en",
            Language::Uz => "uz",
        };
        Ok(Arc::new(Self {
            client: Client::new(lang, persist, tokens, device_id)?,
            account: Mutex::new(None),
            login: Mutex::new(None),
            wave: tokio::sync::Mutex::new(None),
            likes: Mutex::new(None),
            liked_cache: Mutex::new(HashMap::new()),
        }))
    }

    async fn fetch_account(&self, explicit_token: Option<&str>) -> Result<Account> {
        let req = Req::get("/account/status");
        let v = self.client.send_with_token(req, explicit_token).await?;
        let dto: api::AccountStatusDto = serde_json::from_value(v).map_err(|_| {
            Error::api(tr!(
                "неожиданный ответ account/status",
                "unexpected account/status response",
                "account/status kutilmagan javobi"
            ))
        })?;
        let acc = dto.account.unwrap_or_default();
        let uid = acc.uid.clone().ok_or(Error::NotLoggedIn)?;
        let display_name = [&acc.display_name, &acc.full_name, &acc.first_name, &acc.login]
            .into_iter()
            .flatten()
            .find(|s| !s.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| tr!("Пользователь", "User", "Foydalanuvçi").to_string());
        let has_plus = dto.plus.and_then(|p| p.has_plus).unwrap_or(false);
        Ok(Account {
            uid,
            profile: UserProfile {
                display_name,
                login: acc.login,
                subscription: has_plus.then(|| tr!("Яндекс Плюс", "Yandex Plus", "Yandex Plus").to_string()),
                avatar_url: None,
            },
        })
    }

    /// Cached account, fetched on first use.
    async fn account(&self) -> Result<Account> {
        if let Some(a) = lock(&self.account).clone() {
            return Ok(a);
        }
        if !self.client.has_token() {
            return Err(Error::NotLoggedIn);
        }
        let a = self.fetch_account(None).await?;
        *lock(&self.account) = Some(a.clone());
        Ok(a)
    }

    async fn uid(&self) -> Result<String> {
        Ok(self.account().await?.uid)
    }

    fn mark_likes(&self, tracks: &mut [Track]) {
        if let Some(set) = lock(&self.likes).as_ref() {
            for t in tracks.iter_mut().filter(|t| t.liked.is_none()) {
                t.liked = Some(set.contains(&t.id));
            }
        }
    }

    /// Full track objects for `id[:albumId]` ids, in batches, sequentially.
    async fn fetch_tracks(&self, ids: &[String]) -> Result<Vec<Track>> {
        let mut out = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(TRACKS_BATCH) {
            let req = Req::post("/tracks").form("track-ids", chunk.join(",")).form("with-positions", "False");
            let dtos: Vec<api::TrackDto> = self.client.send(req).await?;
            out.extend(convert::tracks(dtos));
        }
        Ok(out)
    }

    fn clear_session(&self) {
        *lock(&self.account) = None;
        *lock(&self.likes) = None;
        lock(&self.liked_cache).clear();
        *lock(&self.login) = None;
    }

    async fn start_wave_session(&self, queue: &[String]) -> Result<Vec<Track>> {
        let (session, tracks) = wave::new_session(&self.client, queue).await?;
        let body =
            wave::feedback_body("radioStarted", &time::iso_now(), None, None, session.batch_id.as_deref());
        if let Err(e) = wave::send_feedback(&self.client, &session, body).await {
            tracing::debug!("yandex: radioStarted feedback failed: {e}");
        }
        *self.wave.lock().await = Some(session);
        Ok(tracks)
    }

    fn fallback_profile() -> UserProfile {
        UserProfile {
            display_name: tr!("Яндекс Музыка", "Yandex Music", "Yandex Music").to_string(),
            login: None,
            subscription: None,
            avatar_url: None,
        }
    }
}

#[async_trait]
impl Provider for YandexProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Yandex
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            wave: true,
            lyrics: true,
            likes: true,
            lossless: true,
            search_limit: SEARCH_LIMIT as u32,
        }
    }

    async fn auth_state(&self) -> AuthState {
        let Some(tokens) = self.client.tokens() else { return AuthState::LoggedOut };
        if tokens.needs_refresh()
            && let Err(e) = self.client.refresh(None).await
        {
            tracing::debug!("yandex: proactive refresh failed: {e}");
        }
        match self.account().await {
            Ok(a) => AuthState::LoggedIn(a.profile),
            Err(Error::NotLoggedIn) => {
                tracing::info!("yandex: stored token rejected, logging out");
                self.client.set_tokens(None);
                self.clear_session();
                AuthState::LoggedOut
            }
            Err(e) => {
                // Offline or service hiccup: keep the session, show a generic name.
                tracing::warn!("yandex: account status failed: {e}");
                AuthState::LoggedIn(Self::fallback_profile())
            }
        }
    }

    fn setup_fields(&self) -> Vec<SetupField> {
        vec![SetupField {
            key: "token".to_string(),
            label: tr!("Или вставьте OAuth-токен", "Or paste an OAuth token", "Yoki OAuth tokenni qöying")
                .to_string(),
            help: tr!(
                "Необязательно: токен Яндекс Музыки, если вход по коду не работает.",
                "Optional: a Yandex Music token, if signing in with a code does not work.",
                "Ixtiyoriy: kod bilan kiriş işlamasa, Yandex Music tokeni."
            )
            .to_string(),
            secret: true,
            optional: true,
            current: self.client.tokens().map(|t| {
                let tail: String =
                    t.access.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
                format!("••••{tail}")
            }),
        }]
    }

    async fn apply_setup(&self, values: Vec<(String, String)>) -> Result<()> {
        let Some(token) = values
            .into_iter()
            .find(|(k, _)| k == "token")
            .map(|(_, v)| v.trim().trim_start_matches("OAuth ").trim().to_string())
            .filter(|v| !v.is_empty())
        else {
            return Ok(()); // optional field left empty
        };
        let account = match self.fetch_account(Some(&token)).await {
            Ok(a) => a,
            Err(Error::NotLoggedIn) => {
                return Err(Error::Api(
                    tr!("токен не подошёл", "the token did not work", "token mos kelmadi").to_string(),
                ));
            }
            Err(e) => return Err(e),
        };
        self.clear_session();
        self.client.set_tokens(Some(Tokens { access: token, refresh: None, expires_at: None }));
        *lock(&self.account) = Some(account);
        Ok(())
    }

    async fn begin_login(&self) -> Result<LoginFlow> {
        let code = auth::request_device_code(&self.client).await?;
        *lock(&self.login) = Some(code.pending.clone());
        Ok(LoginFlow::DeviceCode {
            user_code: code.user_code,
            verification_url: code.verification_url.clone(),
            qr_url: code.verification_url,
            expires_in: code.expires_in,
            poll_interval: code.pending.interval,
        })
    }

    async fn poll_login(&self) -> Result<LoginPoll> {
        let Some(pending) = lock(&self.login).clone() else { return Ok(LoginPoll::Expired) };
        let now = Instant::now();
        if now >= pending.expires {
            *lock(&self.login) = None;
            return Ok(LoginPoll::Expired);
        }
        if now < pending.next_poll {
            return Ok(LoginPoll::Pending);
        }
        let result = auth::poll_token(&self.client, &pending.device_code).await?;
        let update_next = |interval: std::time::Duration| {
            if let Some(p) = lock(&self.login).as_mut() {
                p.interval = interval;
                p.next_poll = Instant::now() + interval;
            }
        };
        match result {
            auth::PollResult::Pending => {
                update_next(pending.interval);
                Ok(LoginPoll::Pending)
            }
            auth::PollResult::SlowDown => {
                update_next(pending.interval + std::time::Duration::from_secs(5));
                Ok(LoginPoll::Pending)
            }
            auth::PollResult::Expired => {
                *lock(&self.login) = None;
                Ok(LoginPoll::Expired)
            }
            auth::PollResult::Denied(msg) => {
                *lock(&self.login) = None;
                Ok(LoginPoll::Denied(msg))
            }
            auth::PollResult::Done(tokens) => {
                self.clear_session();
                self.client.set_tokens(Some(tokens));
                let profile = match self.account().await {
                    Ok(a) => a.profile,
                    Err(e) => {
                        tracing::warn!("yandex: account status after login failed: {e}");
                        Self::fallback_profile()
                    }
                };
                Ok(LoginPoll::Done(profile))
            }
        }
    }

    async fn cancel_login(&self) {
        *lock(&self.login) = None;
    }

    async fn logout(&self) -> Result<()> {
        self.client.set_tokens(None);
        self.clear_session();
        *self.wave.lock().await = None;
        Ok(())
    }

    async fn search(&self, query: &str) -> Result<SearchResults> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(SearchResults::default());
        }
        let req = Req::get("/search")
            .query("text", query)
            .query("type", "all")
            .query("page", 0)
            .query("nocorrect", "false");
        let dto: api::SearchDto = self.client.send(req).await?;
        let mut tracks = convert::tracks(take(dto.tracks));
        self.mark_likes(&mut tracks);
        Ok(SearchResults {
            tracks,
            albums: take(dto.albums).into_iter().filter_map(convert::album).collect(),
            artists: take(dto.artists).into_iter().filter_map(convert::artist).collect(),
            playlists: take(dto.playlists).into_iter().filter_map(convert::playlist).collect(),
        })
    }

    async fn liked_tracks(&self) -> Result<Vec<Track>> {
        let uid = self.uid().await?;
        let dto: api::LikesDto = self.client.send(Req::get(&format!("/users/{uid}/likes/tracks"))).await?;
        let ids: Vec<String> = dto
            .library
            .map(|l| l.tracks)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|s| {
                let id = s.id?;
                Some(match s.album_id {
                    Some(a) if !id.contains(':') => format!("{id}:{a}"),
                    _ => id,
                })
            })
            .collect();
        let bare = |i: &String| i.split(':').next().unwrap_or(i).to_string();
        *lock(&self.likes) = Some(ids.iter().map(bare).collect());
        let missing: Vec<String> = {
            let cache = lock(&self.liked_cache);
            ids.iter().filter(|i| !cache.contains_key(&bare(i))).cloned().collect()
        };
        let fetched = self.fetch_tracks(&missing).await?;
        let mut cache = lock(&self.liked_cache);
        for mut t in fetched {
            t.liked = Some(true);
            cache.insert(t.id.clone(), t);
        }
        Ok(ids.iter().filter_map(|i| cache.get(&bare(i)).cloned()).collect())
    }

    async fn playlists(&self) -> Result<Vec<Playlist>> {
        let uid = self.uid().await?;
        let list: Vec<api::PlaylistDto> =
            self.client.send(Req::get(&format!("/users/{uid}/playlists/list"))).await?;
        Ok(list.into_iter().filter_map(convert::playlist).collect())
    }

    async fn playlist_tracks(&self, playlist: &Playlist) -> Result<Vec<Track>> {
        let (owner, kind) = convert::split_playlist_id(&playlist.id).ok_or(Error::NotFound)?;
        let dto: api::PlaylistDto =
            self.client.send(Req::get(&format!("/users/{owner}/playlists/{kind}"))).await?;
        // Some responses carry only ids; fetch those separately, keep the order.
        let mut order = Vec::new();
        let mut have = HashMap::new();
        let mut missing = Vec::new();
        for item in dto.tracks {
            match (item.track.and_then(|t| convert::track(t, None)), item.id) {
                (Some(t), _) => {
                    order.push(t.id.clone());
                    have.insert(t.id.clone(), t);
                }
                (None, Some(id)) => {
                    order.push(id.clone());
                    missing.push(match item.album_id {
                        Some(a) => format!("{id}:{a}"),
                        None => id,
                    });
                }
                (None, None) => {}
            }
        }
        if !missing.is_empty() {
            for t in self.fetch_tracks(&missing).await? {
                have.insert(t.id.clone(), t);
            }
        }
        let mut tracks: Vec<Track> = order.into_iter().filter_map(|id| have.remove(&id)).collect();
        self.mark_likes(&mut tracks);
        Ok(tracks)
    }

    async fn album_tracks(&self, album_id: &str) -> Result<Vec<Track>> {
        let mut dto: api::AlbumDto =
            self.client.send(Req::get(&format!("/albums/{album_id}/with-tracks"))).await?;
        let volumes = std::mem::take(&mut dto.volumes);
        let mut tracks: Vec<Track> =
            volumes.into_iter().flatten().filter_map(|t| convert::track(t, Some(&dto))).collect();
        self.mark_likes(&mut tracks);
        Ok(tracks)
    }

    async fn artist_tracks(&self, artist_id: &str) -> Result<Vec<Track>> {
        let req = Req::get(&format!("/artists/{artist_id}/tracks")).query("page", 0).query("page-size", 50);
        let dto: api::ArtistTracksDto = self.client.send(req).await?;
        let mut tracks = convert::tracks(dto.tracks);
        self.mark_likes(&mut tracks);
        Ok(tracks)
    }

    async fn set_liked(&self, track: &Track, liked: bool) -> Result<()> {
        let uid = self.uid().await?;
        let action = if liked { "add-multiple" } else { "remove" };
        let req = Req::post(&format!("/users/{uid}/likes/tracks/{action}"))
            .form("track-ids", convert::full_id(track));
        self.client.send_value(req).await?;
        if let Some(set) = lock(&self.likes).as_mut() {
            if liked {
                set.insert(track.id.clone());
            } else {
                set.remove(&track.id);
            }
        }
        Ok(())
    }

    async fn lyrics(&self, track: &Track) -> Result<Option<Lyrics>> {
        lyrics::lyrics(&self.client, track).await
    }

    async fn wave_start(&self) -> Result<Vec<Track>> {
        self.start_wave_session(&[]).await
    }

    async fn wave_next(&self, recent: &[Track]) -> Result<Vec<Track>> {
        let mut queue: Vec<String> = recent
            .iter()
            .rev()
            .filter(|t| t.provider == ProviderKind::Yandex)
            .take(WAVE_QUEUE)
            .map(convert::full_id)
            .collect();
        queue.reverse();
        let session = self.wave.lock().await.clone();
        if let Some(session) = session {
            match wave::next_batch(&self.client, &session, &queue).await {
                Ok(Some((batch, tracks))) => {
                    if let Some(s) = self.wave.lock().await.as_mut() {
                        s.batch_id = Some(batch);
                    }
                    return Ok(tracks);
                }
                Ok(None) | Err(Error::NotFound) => tracing::info!("yandex: wave session expired, restarting"),
                Err(e) => return Err(e),
            }
        }
        self.start_wave_session(&queue).await
    }

    async fn wave_feedback(&self, feedback: WaveFeedback) -> Result<()> {
        let Some(session) = self.wave.lock().await.clone() else { return Ok(()) };
        let (kind, track, played) = match &feedback {
            WaveFeedback::Started { track } => ("trackStarted", track, None),
            WaveFeedback::Finished { track, played } => ("trackFinished", track, Some(played.as_secs_f64())),
            WaveFeedback::Skipped { track, played } => ("skip", track, Some(played.as_secs_f64())),
            WaveFeedback::Liked { track } => ("like", track, None),
            WaveFeedback::Disliked { track } => ("dislike", track, Some(0.0)),
        };
        if track.provider != ProviderKind::Yandex {
            return Ok(());
        }
        let batch = track.extra.as_deref().or(session.batch_id.as_deref());
        let body = wave::feedback_body(kind, &time::iso_now(), Some(&convert::full_id(track)), played, batch);
        match wave::send_feedback(&self.client, &session, body).await {
            Ok(()) => Ok(()),
            Err(e @ (Error::NotLoggedIn | Error::RateLimited)) => Err(e),
            Err(e) => {
                tracing::debug!("yandex: wave feedback {kind} failed: {e}");
                Ok(())
            }
        }
    }

    async fn open(&self, track: &Track, quality: Quality) -> Result<PlaybackSource> {
        if track.provider != ProviderKind::Yandex {
            return Err(Error::Unsupported);
        }
        let resolved = stream::resolve(&self.client, &track.id, quality).await?;
        tracing::info!(
            "yandex: open {} → {} {}kbps ({})",
            track.id,
            resolved.codec,
            resolved.bitrate_kbps.unwrap_or(0),
            resolved.quality
        );
        Ok(PlaybackSource::Stream(stream::start(&self.client.stream_http, resolved).await?))
    }

    async fn report_play(&self, report: PlayReport) -> Result<()> {
        if !self.client.has_token() || report.track.provider != ProviderKind::Yandex {
            return Ok(());
        }
        let uid = match self.uid().await {
            Ok(u) => u,
            Err(_) => return Ok(()),
        };
        let now = time::iso_now();
        let from = if report.from_wave {
            "radio-mobile-user-onyourwave-default"
        } else {
            "desktop_win-own_tracks-track-default"
        };
        let req = Req::post("/play-audio")
            .form("track-id", &report.track.id)
            .form("from-cache", "False")
            .form("from", from)
            .form("play-id", auth::random_hex(16))
            .form("uid", uid)
            .form("timestamp", &now)
            .form("track-length-seconds", report.track.duration_ms / 1000)
            .form("total-played-seconds", format!("{:.1}", report.played.as_secs_f64()))
            .form("end-position-seconds", format!("{:.1}", report.position.as_secs_f64()))
            .form("album-id", report.track.album.as_ref().map(|a| a.id.clone()).unwrap_or_default())
            .form("client-now", &now);
        if let Err(e) = self.client.send_value(req).await {
            tracing::debug!("yandex: play-audio failed: {e}");
        }
        Ok(())
    }
}
