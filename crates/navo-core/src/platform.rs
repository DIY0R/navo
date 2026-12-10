//! OS integration hooks, implemented by `navo-platform`.

use crate::model::Track;
use crate::player::PlayState;
use std::time::Duration;

/// What is playing right now, pushed to the OS on every change.
#[derive(Debug, Clone, PartialEq)]
pub struct NowPlaying {
    pub track: Option<Track>,
    pub state: PlayState,
    pub position: Duration,
    /// Local file path of the cover (already downloaded), if any.
    pub cover_path: Option<std::path::PathBuf>,
}

/// Commands coming from media keys / the Windows flyout / Discord.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MediaKey {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    SeekTo(Duration),
    /// Relative seek in seconds (negative = back).
    SeekBy(i64),
}

/// Media keys (SMTC), Discord Rich Presence, toast notifications.
/// All methods must be cheap and non-blocking.
pub trait PlatformHooks: Send + Sync {
    /// Call when the track, play state changes, or on seek.
    fn update(&self, now: &NowPlaying);
    /// Drain pending media-key presses.
    fn poll_keys(&self) -> Vec<MediaKey>;
    /// Track changed (shows a toast if enabled).
    fn track_changed(&self, _track: &Track, _cover_path: Option<&std::path::Path>) {}
    fn shutdown(&self) {}
}

/// No-op implementation (tests, unsupported OS, integrations disabled).
#[derive(Debug, Default, Clone, Copy)]
pub struct NoPlatform;

impl PlatformHooks for NoPlatform {
    fn update(&self, _now: &NowPlaying) {}
    fn poll_keys(&self) -> Vec<MediaKey> {
        Vec::new()
    }
}
