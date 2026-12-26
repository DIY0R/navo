//! navo-tui: the terminal UI.
//!
//! * [`run`] – the full-screen app (restores the terminal on exit and on panic)
//! * [`demo_context`] – a fictional offline catalogue with a fake player
//! * [`render_snapshot`] + [`buffer_to_svg`] – deterministic screenshots

mod app;
mod art;
pub mod demo;
pub mod glyphs;
mod icons;
mod runtime;
mod snapshot;
#[cfg(test)]
mod stress;
mod svg;
pub mod term;
mod text;
pub mod theme;
mod ui;

use navo_core::config::Config;
use navo_core::tr;
use navo_core::{PlatformHooks, PlayerControl, Provider, ProviderKind};
use std::sync::Arc;

pub use runtime::probe_image_protocol;
pub use snapshot::{Scene, SnapshotOptions, render_snapshot, render_snapshot_with};
pub use svg::{SvgOptions, buffer_to_svg};
pub use term::{ImageHint, TermCaps, TermProgram};

/// Everything the UI needs from the rest of navo.
pub struct AppContext {
    /// One provider per service, in tab order.
    pub providers: Vec<Arc<dyn Provider>>,
    pub player: Arc<dyn PlayerControl>,
    pub platform: Arc<dyn PlatformHooks>,
    pub config: Config,
    pub http: reqwest::Client,
    /// Name of the audio output device, shown by the boot sequence.
    pub audio_device: Option<String>,
    /// Background check for a newer navo: resolves to its version, if any.
    pub update_check: Option<UpdateCheck>,
}

/// See [`AppContext::update_check`].
pub type UpdateCheck = std::pin::Pin<Box<dyn std::future::Future<Output = Option<String>> + Send>>;

/// Run the full-screen UI until the user quits.
pub async fn run(ctx: AppContext) -> anyhow::Result<()> {
    runtime::run(ctx).await
}

/// Offline demo: two fictional services (styled as Yandex and Spotify, the
/// second one logged out to show the login flow) and a player that pretends.
pub fn demo_context() -> AppContext {
    let config = Config::load().unwrap_or_default();
    let providers: Vec<Arc<dyn Provider>> = vec![
        Arc::new(demo::DemoProvider::new(ProviderKind::Yandex, true)),
        Arc::new(demo::DemoProvider::new(ProviderKind::Spotify, false)),
    ];
    let http = reqwest::Client::builder().user_agent(navo_core::USER_AGENT).build().unwrap_or_default();
    AppContext {
        providers,
        player: Arc::new(demo::DemoPlayer::new(config.volume)),
        platform: Arc::new(navo_core::platform::NoPlatform),
        config,
        http,
        audio_device: Some(tr!("демо-плеер", "demo player", "demo pleyer").into()),
        update_check: None,
    }
}
