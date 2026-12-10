//! The [`Provider`] trait: everything the UI needs from a music service.

use crate::model::*;
use crate::player::PlaybackSource;
use crate::{Error, Result};
use async_trait::async_trait;
use std::time::Duration;

/// Login state of a provider.
#[derive(Debug, Clone, PartialEq)]
pub enum AuthState {
    LoggedOut,
    LoggedIn(UserProfile),
    /// The provider can't log in until [`Provider::apply_setup`] gets its fields
    /// (e.g. Spotify needs the user's own Client ID).
    NeedsSetup {
        message: String,
    },
}

/// How the user should complete a login.
#[derive(Debug, Clone, PartialEq)]
pub enum LoginFlow {
    /// Show `user_code` (big) and a QR code of `qr_url`; the user confirms on
    /// another device at `verification_url`. Poll with [`Provider::poll_login`]
    /// every `poll_interval`.
    DeviceCode {
        user_code: String,
        verification_url: String,
        qr_url: String,
        expires_in: Duration,
        poll_interval: Duration,
    },
    /// Open `url` in the browser (the provider listens on a loopback redirect).
    /// Poll with [`Provider::poll_login`] about once per second.
    Browser { url: String, hint: Option<String> },
}

#[derive(Debug, Clone, PartialEq)]
pub enum LoginPoll {
    Pending,
    Done(UserProfile),
    Expired,
    Denied(String),
}

/// A field the user must fill in before login (shown as a form in the UI).
#[derive(Debug, Clone, PartialEq)]
pub struct SetupField {
    /// Stable key passed back to [`Provider::apply_setup`].
    pub key: String,
    pub label: String,
    /// One or two lines of help; may contain a URL.
    pub help: String,
    /// Hide input (API keys).
    pub secret: bool,
    pub optional: bool,
    /// Current value, if any (never the secret itself – use a mask like "••••1234").
    pub current: Option<String>,
}

/// What a provider supports; the UI hides features that are `false`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Capabilities {
    /// Endless personal radio ("Моя волна").
    pub wave: bool,
    pub lyrics: bool,
    pub likes: bool,
    pub lossless: bool,
    /// Max search results per type (Spotify dev-mode caps at 10).
    pub search_limit: u32,
}

/// Radio (wave) feedback so the service can adapt recommendations.
#[derive(Debug, Clone, PartialEq)]
pub enum WaveFeedback {
    Started { track: Track },
    Finished { track: Track, played: Duration },
    Skipped { track: Track, played: Duration },
    Liked { track: Track },
    Disliked { track: Track },
}

/// Play-history report (Yandex `play-audio`); providers may ignore it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayReport {
    pub track: Track,
    pub played: Duration,
    pub position: Duration,
    pub finished: bool,
    pub from_wave: bool,
}

/// A music service. Implementations must be cheap to clone behind `Arc` and
/// safe to call concurrently from UI tasks. All network work is async (tokio).
#[async_trait]
pub trait Provider: Send + Sync + 'static {
    fn kind(&self) -> ProviderKind;
    fn capabilities(&self) -> Capabilities;

    /// Current login state. Should be fast (cached profile), refreshing tokens
    /// if needed.
    async fn auth_state(&self) -> AuthState;

    /// Fields the user must provide before login. Empty = no setup needed.
    fn setup_fields(&self) -> Vec<SetupField> {
        Vec::new()
    }
    /// Store setup values (key → value). Persist them (config / secret store).
    async fn apply_setup(&self, _values: Vec<(String, String)>) -> Result<()> {
        Err(Error::Unsupported)
    }

    /// Start an interactive login. Calling it again restarts the flow.
    async fn begin_login(&self) -> Result<LoginFlow>;
    /// Check the flow started by [`Provider::begin_login`]. On `Done` the
    /// provider has already persisted its tokens.
    async fn poll_login(&self) -> Result<LoginPoll>;
    async fn cancel_login(&self) {}
    async fn logout(&self) -> Result<()>;

    async fn search(&self, query: &str) -> Result<SearchResults>;
    async fn liked_tracks(&self) -> Result<Vec<Track>>;
    async fn playlists(&self) -> Result<Vec<Playlist>>;
    async fn playlist_tracks(&self, playlist: &Playlist) -> Result<Vec<Track>>;
    async fn album_tracks(&self, album_id: &str) -> Result<Vec<Track>>;
    async fn artist_tracks(&self, artist_id: &str) -> Result<Vec<Track>>;
    async fn set_liked(&self, track: &Track, liked: bool) -> Result<()>;
    async fn lyrics(&self, track: &Track) -> Result<Option<Lyrics>>;

    /// Start the personal radio; returns the first batch.
    async fn wave_start(&self) -> Result<Vec<Track>> {
        Err(Error::Unsupported)
    }
    /// Next batch of radio tracks; `recent` are the latest queued tracks.
    async fn wave_next(&self, _recent: &[Track]) -> Result<Vec<Track>> {
        Err(Error::Unsupported)
    }
    async fn wave_feedback(&self, _feedback: WaveFeedback) -> Result<()> {
        Ok(())
    }

    /// Prepare a track for playback. For streamed providers this starts the
    /// download in the background and returns immediately with a reader.
    async fn open(&self, track: &Track, quality: Quality) -> Result<PlaybackSource>;

    async fn report_play(&self, _report: PlayReport) -> Result<()> {
        Ok(())
    }
}
