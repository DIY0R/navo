//! Offline demo: a fictional provider and a player that only pretends to play.

pub mod covers;
pub mod data;

use async_trait::async_trait;
use navo_core::{
    AuthState, Capabilities, Error, LoginFlow, LoginPoll, Lyrics, MediaReader, PlayState, PlaybackSource,
    PlayerControl, PlayerEvent, PlayerSnapshot, Playlist, Provider, ProviderKind, Quality, Result,
    SearchResults, StreamInfo, StreamSource, Track, UserProfile, WaveFeedback,
};
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

// ---------------------------------------------------------------- provider

/// Fake music service backed by [`data`].
pub struct DemoProvider {
    kind: ProviderKind,
    auth: Mutex<AuthState>,
    login_started: Mutex<Option<Instant>>,
    wave_cursor: AtomicUsize,
    /// Simulated network latency.
    latency: Duration,
}

impl DemoProvider {
    pub fn new(kind: ProviderKind, logged_in: bool) -> Self {
        let auth = if logged_in { AuthState::LoggedIn(profile()) } else { AuthState::LoggedOut };
        Self {
            kind,
            auth: Mutex::new(auth),
            login_started: Mutex::new(None),
            wave_cursor: AtomicUsize::new(0),
            latency: Duration::from_millis(350),
        }
    }

    async fn net(&self) {
        tokio::time::sleep(self.latency).await;
    }

    fn require_login(&self) -> Result<()> {
        match &*self.auth.lock().map_err(|_| Error::other("lock"))? {
            AuthState::LoggedIn(_) => Ok(()),
            _ => Err(Error::NotLoggedIn),
        }
    }
}

pub fn profile() -> UserProfile {
    UserProfile {
        display_name: navo_core::tr!("Алекс", "Alex", "Aleks").into(),
        login: Some("alex.demo".into()),
        subscription: Some(navo_core::tr!("Демо-подписка", "Demo plan", "Demo obuna").into()),
        avatar_url: None,
    }
}

/// Device-code flow values used by the demo (and the login screenshot).
pub fn demo_device_flow() -> LoginFlow {
    LoginFlow::DeviceCode {
        user_code: "k7qmx4wd".into(),
        verification_url: "ya.ru/device".into(),
        qr_url: "https://ya.ru/device".into(),
        expires_in: Duration::from_secs(300),
        poll_interval: Duration::from_secs(5),
    }
}

/// Wave order: a fixed shuffle of the whole catalogue.
pub fn wave_tracks(kind: ProviderKind, from: usize, n: usize) -> Vec<Track> {
    let all = data::all_tracks(kind);
    (0..n).map(|i| all[((from + i) * 17 + 5) % all.len()].clone()).collect()
}

#[async_trait]
impl Provider for DemoProvider {
    fn kind(&self) -> ProviderKind {
        self.kind
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities { wave: true, lyrics: true, likes: true, lossless: true, search_limit: 20 }
    }
    async fn auth_state(&self) -> AuthState {
        self.auth.lock().map(|a| a.clone()).unwrap_or(AuthState::LoggedOut)
    }
    async fn begin_login(&self) -> Result<LoginFlow> {
        self.net().await;
        if let Ok(mut s) = self.login_started.lock() {
            *s = Some(Instant::now());
        }
        Ok(demo_device_flow())
    }
    async fn poll_login(&self) -> Result<LoginPoll> {
        let started = self.login_started.lock().ok().and_then(|s| *s);
        match started {
            // the demo "confirms" the code after a while
            Some(t) if t.elapsed() > Duration::from_secs(12) => {
                if let Ok(mut a) = self.auth.lock() {
                    *a = AuthState::LoggedIn(profile());
                }
                Ok(LoginPoll::Done(profile()))
            }
            Some(_) => Ok(LoginPoll::Pending),
            None => Ok(LoginPoll::Expired),
        }
    }
    async fn cancel_login(&self) {
        if let Ok(mut s) = self.login_started.lock() {
            *s = None;
        }
    }
    async fn logout(&self) -> Result<()> {
        if let Ok(mut a) = self.auth.lock() {
            *a = AuthState::LoggedOut;
        }
        Ok(())
    }
    async fn search(&self, query: &str) -> Result<SearchResults> {
        self.require_login()?;
        self.net().await;
        Ok(search(self.kind, query))
    }
    async fn liked_tracks(&self) -> Result<Vec<Track>> {
        self.require_login()?;
        self.net().await;
        Ok(data::liked(self.kind))
    }
    async fn playlists(&self) -> Result<Vec<Playlist>> {
        self.require_login()?;
        self.net().await;
        Ok(data::playlists(self.kind))
    }
    async fn playlist_tracks(&self, playlist: &Playlist) -> Result<Vec<Track>> {
        self.require_login()?;
        self.net().await;
        Ok(data::playlist_tracks(self.kind, &playlist.id))
    }
    async fn album_tracks(&self, album_id: &str) -> Result<Vec<Track>> {
        self.net().await;
        let t: Vec<Track> = data::all_tracks(self.kind)
            .into_iter()
            .filter(|t| t.album.as_ref().is_some_and(|a| a.id == album_id))
            .collect();
        if t.is_empty() { Err(Error::NotFound) } else { Ok(t) }
    }
    async fn artist_tracks(&self, artist_id: &str) -> Result<Vec<Track>> {
        self.net().await;
        let t: Vec<Track> = data::all_tracks(self.kind)
            .into_iter()
            .filter(|t| t.artists.iter().any(|a| a.id == artist_id))
            .collect();
        if t.is_empty() { Err(Error::NotFound) } else { Ok(t) }
    }
    async fn set_liked(&self, _track: &Track, _liked: bool) -> Result<()> {
        self.require_login()?;
        tokio::time::sleep(Duration::from_millis(120)).await;
        Ok(())
    }
    async fn lyrics(&self, track: &Track) -> Result<Option<Lyrics>> {
        tokio::time::sleep(Duration::from_millis(150)).await;
        Ok(data::lyrics(&track.id))
    }
    async fn wave_start(&self) -> Result<Vec<Track>> {
        self.require_login()?;
        self.net().await;
        self.wave_cursor.store(5, Ordering::Relaxed);
        Ok(wave_tracks(self.kind, 0, 5))
    }
    async fn wave_next(&self, _recent: &[Track]) -> Result<Vec<Track>> {
        self.net().await;
        let from = self.wave_cursor.fetch_add(5, Ordering::Relaxed);
        Ok(wave_tracks(self.kind, from, 5))
    }
    async fn wave_feedback(&self, feedback: WaveFeedback) -> Result<()> {
        tracing::debug!(?feedback, "demo wave feedback");
        Ok(())
    }
    async fn open(&self, track: &Track, _quality: Quality) -> Result<PlaybackSource> {
        tokio::time::sleep(Duration::from_millis(120)).await;
        let info = match self.kind {
            ProviderKind::Spotify => StreamInfo {
                codec: "Ogg Vorbis".into(),
                bitrate_kbps: Some(320),
                sample_rate: Some(44_100),
                lossless: false,
            },
            _ => StreamInfo {
                codec: "FLAC".into(),
                bitrate_kbps: None,
                sample_rate: Some(44_100),
                lossless: true,
            },
        };
        let _ = track;
        Ok(PlaybackSource::Stream(StreamSource {
            reader: Box::new(Silence(Cursor::new(Vec::new()))),
            format_hint: Some("flac".into()),
            info,
        }))
    }
}

pub fn search(kind: ProviderKind, query: &str) -> SearchResults {
    let q = query.trim().to_lowercase();
    let all = data::all_tracks(kind);
    let hit = |s: &str| !q.is_empty() && s.to_lowercase().contains(&q);
    let tracks: Vec<Track> = all
        .iter()
        .filter(|t| hit(&t.title) || hit(&t.artist_line()) || t.album.as_ref().is_some_and(|a| hit(&a.title)))
        .cloned()
        .collect();
    let albums = data::ALBUMS
        .iter()
        .filter(|a| hit(a.title) || hit(a.artist))
        .map(|a| navo_core::Album {
            provider: kind,
            id: a.id.into(),
            title: a.title.into(),
            artists: all
                .iter()
                .find(|t| t.album.as_ref().is_some_and(|al| al.id == a.id))
                .map(|t| t.artists.clone())
                .unwrap_or_default(),
            year: Some(a.year),
            cover_url: Some(data::cover_url(a.id)),
            track_count: Some(4),
        })
        .collect();
    let mut artists: Vec<navo_core::Artist> = Vec::new();
    for t in &all {
        for a in &t.artists {
            if hit(&a.name) && !artists.iter().any(|x| x.id == a.id) {
                artists.push(navo_core::Artist {
                    provider: kind,
                    id: a.id.clone(),
                    name: a.name.clone(),
                    cover_url: t.cover_url.clone(),
                    genres: vec!["инди".into()],
                });
            }
        }
    }
    let playlists = data::playlists(kind).into_iter().filter(|p| hit(&p.title)).collect();
    SearchResults { tracks, albums, artists, playlists }
}

struct Silence(Cursor<Vec<u8>>);

impl Read for Silence {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buf)
    }
}
impl Seek for Silence {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.0.seek(pos)
    }
}
impl MediaReader for Silence {
    fn byte_len(&self) -> Option<u64> {
        Some(0)
    }
}

// ---------------------------------------------------------------- player

struct PlayerInner {
    state: PlayState,
    duration: Option<Duration>,
    /// Position at `since` (or the frozen position when not playing).
    base: Duration,
    since: Option<Instant>,
    volume: f32,
    info: Option<StreamInfo>,
    ended_sent: bool,
}

/// Pretends to play: the position advances in real time and the spectrum is
/// synthesised.
pub struct DemoPlayer {
    inner: Mutex<PlayerInner>,
    events: broadcast::Sender<PlayerEvent>,
    epoch: Instant,
}

impl Default for DemoPlayer {
    fn default() -> Self {
        Self::new(0.7)
    }
}

impl DemoPlayer {
    pub fn new(volume: f32) -> Self {
        let (events, _) = broadcast::channel(64);
        Self {
            inner: Mutex::new(PlayerInner {
                state: PlayState::Stopped,
                duration: None,
                base: Duration::ZERO,
                since: None,
                volume,
                info: None,
                ended_sent: false,
            }),
            events,
            epoch: Instant::now(),
        }
    }

    fn with<R>(&self, f: impl FnOnce(&mut PlayerInner) -> R) -> Option<R> {
        self.inner.lock().ok().map(|mut g| f(&mut g))
    }

    fn emit(&self, e: PlayerEvent) {
        let _ = self.events.send(e);
    }
}

fn position(i: &PlayerInner) -> Duration {
    let p = match i.since {
        Some(s) => i.base + s.elapsed(),
        None => i.base,
    };
    match i.duration {
        Some(d) => p.min(d),
        None => p,
    }
}

impl PlayerControl for DemoPlayer {
    fn load(&self, source: PlaybackSource, duration_hint: Option<Duration>, autoplay: bool) {
        let info = match &source {
            PlaybackSource::Stream(s) => Some(s.info.clone()),
            PlaybackSource::External(e) => Some(e.info()),
        };
        let state = self.with(|i| {
            i.duration = duration_hint;
            i.base = Duration::ZERO;
            i.since = autoplay.then(Instant::now);
            i.info = info;
            i.ended_sent = false;
            i.state = if autoplay { PlayState::Playing } else { PlayState::Paused };
            i.state
        });
        if let Some(s) = state {
            self.emit(PlayerEvent::StateChanged(s));
        }
    }
    fn play(&self) {
        let changed = self.with(|i| {
            if i.state == PlayState::Paused {
                i.since = Some(Instant::now());
                i.state = PlayState::Playing;
                true
            } else {
                false
            }
        });
        if changed == Some(true) {
            self.emit(PlayerEvent::StateChanged(PlayState::Playing));
        }
    }
    fn pause(&self) {
        let changed = self.with(|i| {
            if i.state == PlayState::Playing {
                i.base = position(i);
                i.since = None;
                i.state = PlayState::Paused;
                true
            } else {
                false
            }
        });
        if changed == Some(true) {
            self.emit(PlayerEvent::StateChanged(PlayState::Paused));
        }
    }
    fn toggle(&self) {
        match self.with(|i| i.state) {
            Some(PlayState::Playing) => self.pause(),
            _ => self.play(),
        }
    }
    fn stop(&self) {
        self.with(|i| {
            i.state = PlayState::Stopped;
            i.base = Duration::ZERO;
            i.since = None;
        });
        self.emit(PlayerEvent::StateChanged(PlayState::Stopped));
    }
    fn seek(&self, pos: Duration) {
        self.with(|i| {
            let pos = i.duration.map_or(pos, |d| pos.min(d));
            i.base = pos;
            i.ended_sent = false;
            if i.since.is_some() {
                i.since = Some(Instant::now());
            }
        });
    }
    fn set_volume(&self, volume: f32) {
        self.with(|i| i.volume = volume.clamp(0.0, 1.0));
    }
    fn snapshot(&self) -> PlayerSnapshot {
        let (snap, ended) = self
            .with(|i| {
                let pos = position(i);
                let mut ended = false;
                if i.state == PlayState::Playing && i.duration.is_some_and(|d| pos >= d) && !i.ended_sent {
                    i.ended_sent = true;
                    i.base = pos;
                    i.since = None;
                    i.state = PlayState::Stopped;
                    ended = true;
                }
                (
                    PlayerSnapshot {
                        state: i.state,
                        position: pos,
                        duration: i.duration,
                        volume: i.volume,
                        info: i.info.clone(),
                        buffered: 1.0,
                    },
                    ended,
                )
            })
            .unwrap_or_default();
        if ended {
            self.emit(PlayerEvent::TrackEnded);
        }
        snap
    }
    fn spectrum(&self, bands: &mut [f32]) {
        let playing = self.with(|i| i.state == PlayState::Playing).unwrap_or(false);
        if !playing {
            bands.fill(0.0);
            return;
        }
        synth_spectrum(self.epoch.elapsed().as_secs_f64(), bands);
    }
    fn subscribe(&self) -> broadcast::Receiver<PlayerEvent> {
        self.events.subscribe()
    }
}

/// A lively, deterministic fake spectrum at time `t` (seconds).
pub fn synth_spectrum(t: f64, bands: &mut [f32]) {
    let n = bands.len().max(2) as f64;
    let beat_phase = (t * 2.0).fract(); // 120 bpm
    let kick = (-beat_phase * 7.0).exp();
    let hat_phase = (t * 4.0 + 0.5).fract();
    let hat = (-hat_phase * 10.0).exp();
    for (i, b) in bands.iter_mut().enumerate() {
        let x = i as f64 / (n - 1.0);
        let envelope = 0.72 * (-1.5 * x).exp() + 0.2;
        let k = i as f64;
        let wobble = 0.5
            + 0.22 * (t * 1.7 + k * 0.9).sin()
            + 0.16 * (t * 3.1 + k * 2.3).sin()
            + 0.12 * (t * 5.3 + k * 0.37).sin();
        let mut v = envelope * wobble;
        v += kick * 0.45 * (1.0 - x).powi(3);
        v += hat * 0.25 * x.powi(2);
        // a melodic bump that slowly wanders across the mids
        let centre = 0.45 + 0.2 * (t * 0.31).sin();
        v += 0.25 * (-((x - centre) / 0.08).powi(2)).exp() * (0.6 + 0.4 * (t * 2.6).sin());
        *b = v.clamp(0.0, 1.0) as f32;
    }
}
