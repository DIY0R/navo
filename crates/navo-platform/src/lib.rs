//! OS integration for navo, implementing [`navo_core::PlatformHooks`]:
//!
//! * media keys and "now playing": Windows SMTC (media keys, volume flyout,
//!   lock screen), macOS `MPNowPlayingInfoCenter` / `MPRemoteCommandCenter`
//!   (media keys, Control Center, AirPods) — both via souvlaki ([`smtc`]);
//! * notifications on track change (Windows toasts, macOS `osascript`),
//!   debounced;
//! * Discord Rich Presence (all platforms; needs an application id).
//!
//! Every hook call only sends a message to a background worker thread. On
//! macOS the process's main thread must run an AppKit loop for the media
//! keys to arrive: see [`run_on_main_thread`].

mod activity;
mod debounce;
mod discord;
mod keys;
mod mainloop;
#[cfg(target_os = "macos")]
mod notify_mac;
#[cfg(any(windows, target_os = "macos"))]
mod smtc;
#[cfg(windows)]
mod toast;
mod util;

pub use keys::{Control, SEEK_STEP_SECS, map_control};
pub use mainloop::run_on_main_thread;

/// Does this OS have media keys / now-playing integration?
pub const HAS_MEDIA_KEYS: bool = cfg!(any(windows, target_os = "macos"));
/// Does this OS have track-change notifications?
pub const HAS_NOTIFICATIONS: bool = cfg!(any(windows, target_os = "macos"));

use debounce::Debouncer;
use navo_core::config::IntegrationsConfig;
use navo_core::platform::NoPlatform;
use navo_core::{MediaKey, NowPlaying, PlatformHooks, PlayState, Track};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How the app presents itself to the OS.
#[derive(Debug, Clone, Copy)]
pub struct AppIdentity {
    /// Display name, e.g. "navo".
    pub name: &'static str,
    /// AppUserModelID for toasts, e.g. "DIY0R.navo".
    pub aumid: &'static str,
}

impl Default for AppIdentity {
    fn default() -> Self {
        Self { name: "navo", aumid: "DIY0R.navo" }
    }
}

/// navo's own Discord application id, used when the config has none.
/// `None` until one is registered – Rich Presence is then off by default.
pub const BUILTIN_DISCORD_APP_ID: Option<&str> = None;

/// A track must stay current this long before its toast is shown.
const TOAST_QUIET: Duration = Duration::from_millis(1500);
/// Upper bound for the worker's sleep.
const IDLE_WAKE: Duration = Duration::from_secs(5);

/// Build the platform hooks for this OS and configuration.
pub fn create(cfg: &IntegrationsConfig, app: AppIdentity) -> Arc<dyn PlatformHooks> {
    let discord_id = cfg
        .discord
        .then(|| cfg.discord_app_id.clone().or(BUILTIN_DISCORD_APP_ID.map(str::to_string)))
        .flatten()
        .filter(|id| !id.trim().is_empty());
    let toasts = cfg.notifications && HAS_NOTIFICATIONS;
    let media_keys = cfg.media_keys && HAS_MEDIA_KEYS;
    if discord_id.is_none() && !toasts && !media_keys {
        tracing::debug!("no platform integrations enabled");
        return Arc::new(NoPlatform);
    }
    match Platform::start(app, discord_id, toasts, media_keys) {
        Some(p) => Arc::new(p),
        None => Arc::new(NoPlatform),
    }
}

enum Msg {
    Update(Box<NowPlaying>),
    TrackChanged(Box<Track>, Option<PathBuf>),
    Shutdown,
}

struct Platform {
    tx: Mutex<Sender<Msg>>,
    keys: keys::KeyQueue,
    done: Mutex<Option<mpsc::Receiver<()>>>,
}

impl Platform {
    fn start(app: AppIdentity, discord_id: Option<String>, toasts: bool, media_keys: bool) -> Option<Self> {
        let (tx, rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let keys = keys::KeyQueue::default();
        let worker_keys = keys.clone();
        let res = std::thread::Builder::new().name("navo-platform".into()).spawn(move || {
            let mut w = Worker::new(app, discord_id, toasts, media_keys, worker_keys);
            w.run(rx);
            let _ = done_tx.send(());
        });
        if let Err(e) = res {
            tracing::warn!("cannot start platform thread: {e}");
            return None;
        }
        Some(Self { tx: Mutex::new(tx), keys, done: Mutex::new(Some(done_rx)) })
    }

    fn send(&self, msg: Msg) {
        let _ = self.tx.lock().unwrap_or_else(|e| e.into_inner()).send(msg);
    }
}

impl PlatformHooks for Platform {
    fn update(&self, now: &NowPlaying) {
        self.send(Msg::Update(Box::new(now.clone())));
    }

    fn poll_keys(&self) -> Vec<MediaKey> {
        self.keys.drain()
    }

    fn track_changed(&self, track: &Track, cover_path: Option<&Path>) {
        self.send(Msg::TrackChanged(Box::new(track.clone()), cover_path.map(Path::to_path_buf)));
    }

    fn shutdown(&self) {
        self.send(Msg::Shutdown);
        // Give the worker a moment to clear the Discord presence.
        if let Some(done) = self.done.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = done.recv_timeout(Duration::from_millis(500));
        }
    }
}

impl Drop for Platform {
    fn drop(&mut self) {
        self.send(Msg::Shutdown);
    }
}

struct Worker {
    discord: Option<discord::Discord>,
    /// Notifications on: the AUMID on Windows, "osascript" on macOS.
    toasts: Option<&'static str>,
    toast_queue: Debouncer<(Box<Track>, Option<PathBuf>)>,
    #[cfg(any(windows, target_os = "macos"))]
    smtc: Option<Sender<smtc::SmtcMsg>>,
}

impl Worker {
    fn new(
        app: AppIdentity,
        discord_id: Option<String>,
        toasts: bool,
        media_keys: bool,
        keys: keys::KeyQueue,
    ) -> Self {
        #[cfg(windows)]
        let toast_aumid = toasts.then(|| toast::resolve_aumid(app.name, app.aumid));
        #[cfg(target_os = "macos")]
        let toast_aumid = {
            let _ = app.aumid;
            toasts.then_some("osascript")
        };
        #[cfg(not(any(windows, target_os = "macos")))]
        let toast_aumid = {
            let _ = (toasts, app.aumid);
            None
        };
        #[cfg(any(windows, target_os = "macos"))]
        let smtc = if media_keys { smtc::spawn(app.name, keys) } else { None };
        #[cfg(not(any(windows, target_os = "macos")))]
        let _ = (media_keys, keys);
        Self {
            discord: discord_id.map(discord::Discord::new),
            toasts: toast_aumid,
            toast_queue: Debouncer::new(TOAST_QUIET),
            #[cfg(any(windows, target_os = "macos"))]
            smtc,
        }
    }

    fn run(&mut self, rx: mpsc::Receiver<Msg>) {
        loop {
            let now = Instant::now();
            let wake = [self.toast_queue.deadline(), self.discord.as_ref().and_then(|d| d.next_wakeup())]
                .into_iter()
                .flatten()
                .min()
                .map_or(IDLE_WAKE, |t| t.saturating_duration_since(now).min(IDLE_WAKE));
            match rx.recv_timeout(wake) {
                Ok(Msg::Update(np)) => self.on_update(*np),
                Ok(Msg::TrackChanged(track, cover)) => {
                    if self.toasts.is_some() {
                        self.toast_queue.push((track, cover), Instant::now());
                    }
                }
                Ok(Msg::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.tick(Instant::now());
        }
        if let Some(d) = self.discord.as_mut() {
            d.shutdown();
        }
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(s) = self.smtc.take() {
            let _ = s.send(smtc::SmtcMsg::Shutdown);
        }
    }

    fn on_update(&mut self, np: NowPlaying) {
        if np.state == PlayState::Stopped || np.track.is_none() {
            self.toast_queue.cancel();
        }
        if let Some(d) = self.discord.as_mut() {
            d.set(activity::build(&np, util::unix_now()));
        }
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(s) = &self.smtc {
            let _ = s.send(smtc::SmtcMsg::Update(Box::new(np)));
        }
    }

    fn tick(&mut self, now: Instant) {
        if let Some((track, cover)) = self.toast_queue.poll(now) {
            #[cfg(windows)]
            if let Some(aumid) = self.toasts {
                toast::show(aumid, &track, cover.as_deref());
            }
            #[cfg(target_os = "macos")]
            if self.toasts.is_some() {
                let _ = cover;
                notify_mac::show(&track);
            }
            #[cfg(not(any(windows, target_os = "macos")))]
            let _ = (track, cover);
        }
        if let Some(d) = self.discord.as_mut() {
            d.poll(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_integrations_give_noop() {
        let cfg = IntegrationsConfig {
            media_keys: false,
            discord: true,
            discord_app_id: None,
            notifications: false,
        };
        let p = create(&cfg, AppIdentity::default());
        p.update(&NowPlaying {
            track: None,
            state: PlayState::Stopped,
            position: Duration::ZERO,
            cover_path: None,
        });
        assert!(p.poll_keys().is_empty());
        p.shutdown();
    }

    #[test]
    fn discord_only_platform_runs_without_discord() {
        // Discord is not running in CI: the worker must stay quiet and responsive.
        let cfg = IntegrationsConfig {
            media_keys: false,
            discord: true,
            discord_app_id: Some("123456789012345678".into()),
            notifications: true,
        };
        let p = create(&cfg, AppIdentity::default());
        let t = Instant::now();
        p.update(&NowPlaying {
            track: None,
            state: PlayState::Stopped,
            position: Duration::ZERO,
            cover_path: None,
        });
        assert!(p.poll_keys().is_empty());
        p.shutdown();
        assert!(t.elapsed() < Duration::from_secs(2));
    }

    /// macOS: the real backends start, take a track, a state change and a
    /// track-change notification, and shut down — without panicking and
    /// without an AppKit loop (the CI runner has none).
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_hooks_start_update_and_stop() {
        use navo_core::{AlbumRef, ArtistRef, ProviderKind};
        let cfg = IntegrationsConfig {
            media_keys: true,
            discord: false,
            discord_app_id: None,
            notifications: true,
        };
        let p = create(&cfg, AppIdentity::default());
        let track = Track {
            provider: ProviderKind::Yandex,
            id: "t1".into(),
            title: "Песня".into(),
            version: None,
            artists: vec![ArtistRef { id: "a1".into(), name: "Артист".into() }],
            album: Some(AlbumRef { id: "al1".into(), title: "Альбом".into() }),
            duration_ms: 180_000,
            cover_url: None,
            explicit: false,
            available: true,
            liked: None,
            has_lyrics: false,
            has_synced_lyrics: false,
            extra: None,
        };
        let now = NowPlaying {
            track: Some(track.clone()),
            state: PlayState::Playing,
            position: Duration::from_secs(12),
            cover_path: None,
        };
        p.update(&now);
        p.track_changed(&track, None);
        p.update(&NowPlaying { state: PlayState::Paused, ..now.clone() });
        // let the debounced notification fire (osascript) and the controls settle
        std::thread::sleep(Duration::from_millis(2200));
        assert!(p.poll_keys().is_empty());
        p.update(&NowPlaying {
            track: None,
            state: PlayState::Stopped,
            position: Duration::ZERO,
            cover_path: None,
        });
        let t = Instant::now();
        p.shutdown();
        assert!(t.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn main_thread_helper_returns_the_result() {
        // without an app loop the closure runs inline on every OS
        assert_eq!(run_on_main_thread(false, || 42), 42);
    }
}
