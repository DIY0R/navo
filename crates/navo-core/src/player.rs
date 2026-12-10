//! Playback contracts.
//!
//! A provider turns a [`Track`](crate::Track) into a [`PlaybackSource`]:
//! * [`PlaybackSource::Stream`] – encoded bytes (MP3/AAC/FLAC) that navo's own
//!   engine decodes and plays (Yandex Music).
//! * [`PlaybackSource::External`] – a player that produces sound by itself
//!   (Spotify Soloist / Spotify app via Connect); the engine only forwards
//!   commands to it.
//!
//! The UI only ever talks to [`PlayerControl`], implemented by `navo-audio`.

use crate::Result;
use async_trait::async_trait;
use std::io::{Read, Seek};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast;

/// Random-access byte source for the decoder. Must not block for long on the
/// audio thread – the engine decodes on its own thread.
pub trait MediaReader: Read + Seek + Send + Sync {
    /// Total size in bytes if known.
    fn byte_len(&self) -> Option<u64>;
    fn is_seekable(&self) -> bool {
        true
    }
    /// Download progress 0.0..=1.0, if meaningful.
    fn buffered_fraction(&self) -> Option<f32> {
        None
    }
}

/// Technical info about what is actually playing (shown in the UI).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StreamInfo {
    /// "FLAC", "AAC", "MP3", "Spotify"…
    pub codec: String,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate: Option<u32>,
    pub lossless: bool,
}

pub struct StreamSource {
    pub reader: Box<dyn MediaReader>,
    /// File extension hint for the probe: "mp3", "flac", "aac", "m4a", "ogg".
    pub format_hint: Option<String>,
    pub info: StreamInfo,
}

impl std::fmt::Debug for StreamSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StreamSource")
            .field("format_hint", &self.format_hint)
            .field("info", &self.info)
            .finish_non_exhaustive()
    }
}

/// Events from an external player.
#[derive(Debug, Clone, PartialEq)]
pub enum ExternalEvent {
    Playing { position: Duration },
    Paused { position: Duration },
    Position(Duration),
    Ended,
    Error(String),
}

/// A player that outputs audio itself (e.g. Spotify Soloist). The track is
/// already selected when the provider returns it from `open`.
#[async_trait]
pub trait ExternalPlayback: Send + Sync {
    /// Start playing the track this handle was created for, from `position`.
    async fn play(&self, position: Duration) -> Result<()>;
    async fn pause(&self) -> Result<()>;
    async fn resume(&self) -> Result<()>;
    async fn seek(&self, position: Duration) -> Result<()>;
    /// 0.0..=1.0
    async fn set_volume(&self, volume: f32) -> Result<()>;
    async fn stop(&self) -> Result<()>;
    fn subscribe(&self) -> broadcast::Receiver<ExternalEvent>;
    /// PID of the process producing the sound, for the loopback visualizer.
    fn audio_pid(&self) -> Option<u32> {
        None
    }
    fn info(&self) -> StreamInfo;
}

pub enum PlaybackSource {
    Stream(StreamSource),
    External(Arc<dyn ExternalPlayback>),
}

impl std::fmt::Debug for PlaybackSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Stream(s) => f.debug_tuple("Stream").field(s).finish(),
            Self::External(e) => f.debug_tuple("External").field(&e.info()).finish(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayState {
    #[default]
    Stopped,
    /// Opening / buffering.
    Loading,
    Playing,
    Paused,
}

/// Cheap copy of the player state; the UI polls it every frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerSnapshot {
    pub state: PlayState,
    pub position: Duration,
    pub duration: Option<Duration>,
    /// 0.0..=1.0
    pub volume: f32,
    pub info: Option<StreamInfo>,
    /// Download progress 0.0..=1.0 (1.0 for external players).
    pub buffered: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlayerEvent {
    StateChanged(PlayState),
    /// The current track played to its end – the UI advances the queue.
    TrackEnded,
    Error(String),
}

/// The playback engine as seen by the UI. Methods are non-blocking: they
/// enqueue a command and return.
pub trait PlayerControl: Send + Sync {
    /// Replace the current track. `duration_hint` comes from track metadata.
    fn load(&self, source: PlaybackSource, duration_hint: Option<Duration>, autoplay: bool);
    fn play(&self);
    fn pause(&self);
    fn toggle(&self);
    fn stop(&self);
    fn seek(&self, position: Duration);
    /// 0.0..=1.0
    fn set_volume(&self, volume: f32);
    fn snapshot(&self) -> PlayerSnapshot;
    /// Fill `bands` (log-spaced, low→high) with levels in 0.0..=1.0. Zeros when
    /// nothing plays or no audio data is available.
    fn spectrum(&self, bands: &mut [f32]);
    fn subscribe(&self) -> broadcast::Receiver<PlayerEvent>;
}
