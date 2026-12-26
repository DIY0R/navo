//! Shared contract for every navo crate.
//!
//! * [`model`]    – tracks, albums, playlists, lyrics …
//! * [`provider`] – the [`Provider`] trait that Yandex Music / Spotify implement
//! * [`player`]   – [`PlaybackSource`] (what a provider hands to the engine) and
//!   [`PlayerControl`] (what the UI talks to)
//! * [`stream`]   – [`progressive`] in-memory download buffer (Read + Seek)
//! * [`queue`]    – play queue with shuffle / repeat
//! * [`config`], [`paths`], [`secrets`] – settings and token storage
//! * [`i18n`]     – interface language and the [`tr!`] / [`trf!`] macros
//! * [`platform`] – OS integration hooks (media keys, Discord, toasts)

pub mod config;
pub mod error;
pub mod i18n;
pub mod model;
pub mod paths;
pub mod platform;
pub mod player;
pub mod provider;
pub mod queue;
pub mod secrets;
pub mod stream;

pub use error::{Error, Result};
pub use model::*;
pub use platform::{MediaKey, NowPlaying, PlatformHooks};
pub use player::{
    ExternalEvent, ExternalPlayback, MediaReader, PlayState, PlaybackSource, PlayerControl, PlayerEvent,
    PlayerSnapshot, StreamInfo, StreamSource,
};
pub use provider::{
    AuthState, Capabilities, LoginFlow, LoginPoll, PlayReport, Provider, SetupField, WaveFeedback,
};
pub use queue::{Queue, QueueOrigin, RepeatMode};
pub use stream::{BufferReader, BufferWriter, progressive};

/// HTTP user agent for requests that are not impersonating an official client.
pub const USER_AGENT: &str = concat!("navo/", env!("CARGO_PKG_VERSION"));

/// App version string.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
