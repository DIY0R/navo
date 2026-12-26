//! Playback through Spotify Soloist, the official headless Connect player.
//!
//! [`SoloistManager`] owns the `soloist` child process and one WebSocket
//! connection to it; [`SoloistPlayback`] is the per-track handle handed to the
//! audio engine as [`PlaybackSource::External`](navo_core::PlaybackSource).

pub mod link;
pub mod process;
pub mod protocol;

use crate::store::{self, SecretStore};
use async_trait::async_trait;
use link::{ActiveTrack, Link, Live, SharedLive, lock, spawn_link, wait_until};
use navo_core::{Error, ExternalEvent, ExternalPlayback, Result, StreamInfo};
use navo_core::{tr, trf};
use process::{LogInfo, SpawnPlan};
use protocol::Command;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::process::Child;
use tokio::sync::{Notify, broadcast, watch};

const PORT_TIMEOUT: Duration = Duration::from_secs(20);
const AUTH_TIMEOUT: Duration = Duration::from_secs(8);

/// Where Soloist lives and how to start it.
#[derive(Debug, Clone)]
pub struct SoloistSettings {
    /// `spotify.soloist_path` from the config.
    pub configured_path: Option<PathBuf>,
    /// Folder searched when no path is configured.
    pub default_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub device_name: String,
    pub initial_volume: Option<u8>,
}

/// For the UI / `navo doctor`.
#[derive(Debug, Clone, PartialEq)]
pub enum SoloistStatus {
    /// No `soloist(.exe)` found.
    Missing { download_page: String },
    /// Binary present, but no API key stored.
    NeedsKey { path: PathBuf },
    /// Binary and key present, not running yet.
    Found { path: PathBuf },
    /// Running, waiting to be picked in a Spotify app once.
    NotPaired { path: PathBuf, pid: Option<u32> },
    /// Running and logged in.
    Ready { path: PathBuf, pid: Option<u32> },
    /// The last start failed (expired build, bad key…).
    Failed { path: PathBuf, message: String },
}

struct Running {
    /// `None` when attached to an external Soloist (tests).
    child: Option<Child>,
    link: Link,
    log: Option<watch::Receiver<LogInfo>>,
}

impl Running {
    fn alive(&mut self) -> bool {
        let child_ok = match &mut self.child {
            Some(c) => matches!(c.try_wait(), Ok(None)),
            None => true,
        };
        child_ok && !self.link.is_finished()
    }
}

pub struct SoloistManager {
    settings: RwLock<SoloistSettings>,
    store: Arc<dyn SecretStore>,
    live: SharedLive,
    run: tokio::sync::Mutex<Option<Running>>,
    pid: AtomicU32,
    next_handle: AtomicU64,
    last_error: Mutex<Option<String>>,
}

impl SoloistManager {
    pub fn new(settings: SoloistSettings, store: Arc<dyn SecretStore>) -> Arc<Self> {
        Arc::new(Self {
            settings: RwLock::new(settings),
            store,
            live: Arc::new((Mutex::new(Live::default()), Notify::new())),
            run: tokio::sync::Mutex::new(None),
            pid: AtomicU32::new(0),
            next_handle: AtomicU64::new(1),
            last_error: Mutex::new(None),
        })
    }

    fn settings(&self) -> SoloistSettings {
        self.settings.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn set_configured_path(&self, path: Option<PathBuf>) {
        self.settings.write().unwrap_or_else(|e| e.into_inner()).configured_path = path;
    }

    pub fn exe(&self) -> (PathBuf, bool) {
        let s = self.settings();
        process::locate(s.configured_path.as_deref(), &s.default_dir)
    }

    fn key(&self) -> Option<String> {
        self.store.get(store::SOLOIST_KEY).ok().flatten().filter(|k| !k.trim().is_empty())
    }

    pub fn pid(&self) -> Option<u32> {
        Some(self.pid.load(Ordering::Relaxed)).filter(|p| *p != 0)
    }

    fn set_error(&self, e: Option<String>) {
        *self.last_error.lock().unwrap_or_else(|e| e.into_inner()) = e;
    }

    pub fn status(&self) -> SoloistStatus {
        let (path, exists) = self.exe();
        if !exists {
            return SoloistStatus::Missing { download_page: process::DOWNLOAD_PAGE.to_string() };
        }
        if self.key().is_none() {
            return SoloistStatus::NeedsKey { path };
        }
        if let Some(message) = self.last_error.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return SoloistStatus::Failed { path, message };
        }
        let l = lock(&self.live);
        let pid = self.pid();
        match (l.connected, l.logged_in) {
            (true, Some(true)) => SoloistStatus::Ready { path, pid },
            (true, _) => SoloistStatus::NotPaired { path, pid },
            _ => SoloistStatus::Found { path },
        }
    }

    fn pair_message(&self) -> String {
        trf!(
            "откройте Spotify на телефоне или ПК в той же сети и выберите устройство «{}» (нужно один раз)",
            "open Spotify on a phone or PC on the same network and pick the device “{}” (needed once)",
            "şu tarmoqdagi telefon yoki kompyuterda Spotifyni oçing va «{}» qurilmasini tanlang (bir marta kerak)",
            self.settings().device_name
        )
    }

    /// Start Soloist if needed and make sure it is logged in.
    pub async fn ensure_ready(&self) -> Result<()> {
        let mut run = self.run.lock().await;
        let alive = run.as_mut().is_some_and(Running::alive);
        if !alive {
            if let Some(c) = run.take().as_mut().and_then(|old| old.child.as_mut()) {
                let _ = c.start_kill();
            }
            match self.start().await {
                Ok(r) => {
                    *run = Some(r);
                    self.set_error(None);
                }
                Err(e) => {
                    self.set_error(Some(e.to_string()));
                    return Err(e);
                }
            }
        }
        drop(run);
        wait_until(&self.live, AUTH_TIMEOUT, |l| l.connected && l.logged_in.is_some()).await;
        let l = lock(&self.live);
        match l.logged_in {
            Some(true) => Ok(()),
            Some(false) => Err(Error::NeedsSetup(self.pair_message())),
            None if l.connected => Err(Error::NeedsSetup(self.pair_message())),
            None => Err(Error::Playback(
                tr!("нет связи с Soloist", "no connection to Soloist", "Soloist bilan aloqa yöq").into(),
            )),
        }
    }

    async fn start(&self) -> Result<Running> {
        let s = self.settings();
        let (exe, exists) = self.exe();
        if !exists {
            if let Some(note) = process::platform_note() {
                return Err(Error::NeedsSetup(note.into()));
            }
            return Err(Error::NeedsSetup(trf!(
                "скачайте Spotify Soloist ({}) и положите {} в {} или укажите путь в настройках",
                "download Spotify Soloist ({}) and put {} into {}, or set its path in the settings",
                "Spotify Soloistni yuklab oling ({}) va {} ni {} ga qöying yoki sozlamalarda yölini körsating",
                process::DOWNLOAD_PAGE,
                process::exe_name(),
                s.default_dir.display()
            )));
        }
        let Some(key) = self.key() else {
            return Err(Error::NeedsSetup(
                tr!(
                    "введите API-ключ Soloist (developer.spotify.com/dashboard, аккаунт с Premium)",
                    "enter the Soloist API key (developer.spotify.com/dashboard, a Premium account)",
                    "Soloist API kalitini kiriting (developer.spotify.com/dashboard, Premium akkaunt)"
                )
                .into(),
            ));
        };
        let plan = SpawnPlan {
            exe: &exe,
            key: &key,
            device_name: &s.device_name,
            data_dir: &s.data_dir,
            cache_dir: &s.cache_dir,
            initial_volume: s.initial_volume,
            pair_only: false,
        };
        let mut spawned = process::spawn(&plan)?;
        tracing::info!("soloist: started pid {:?}", spawned.pid);
        let port =
            match process::wait_for_port(&mut spawned.child, &mut spawned.log, &s.data_dir, PORT_TIMEOUT)
                .await
            {
                Ok(p) => p,
                Err(e) => {
                    let _ = spawned.child.start_kill();
                    return Err(e);
                }
            };
        self.pid.store(spawned.pid.unwrap_or(0), Ordering::Relaxed);
        Ok(self.connect(port, Some(spawned.child), Some(spawned.log)))
    }

    fn connect(&self, port: u16, child: Option<Child>, log: Option<watch::Receiver<LogInfo>>) -> Running {
        {
            let mut l = lock(&self.live);
            let active = l.active.take();
            *l = Live { active, ..Live::default() };
        }
        Running { child, link: spawn_link(port, self.live.clone()), log }
    }

    /// Use an already running Soloist on `port` (tests, or a user-run daemon).
    pub async fn attach(&self, port: u16) {
        *self.run.lock().await = Some(self.connect(port, None, None));
    }

    /// Wait until the user picks the device in a Spotify app.
    pub async fn wait_paired(&self, timeout: Duration) -> Result<()> {
        match self.ensure_ready().await {
            Err(Error::NeedsSetup(_)) => {}
            other => return other,
        }
        if wait_until(&self.live, timeout, |l| l.logged_in == Some(true)).await {
            Ok(())
        } else {
            Err(Error::NeedsSetup(self.pair_message()))
        }
    }

    async fn send(&self, cmd: Command) -> Result<()> {
        let run = self.run.lock().await;
        match run.as_ref() {
            Some(r) if r.link.send(cmd) => Ok(()),
            _ => Err(Error::Playback(
                tr!("Soloist не запущен", "Soloist is not running", "Soloist işga tuşmagan").into(),
            )),
        }
    }

    /// Pause, release the Connect device and stop the process.
    pub async fn shutdown(&self) {
        let mut run = self.run.lock().await;
        let Some(mut r) = run.take() else { return };
        let (active, playing) = {
            let l = lock(&self.live);
            (l.is_active, l.status == protocol::Status::Playing)
        };
        if active {
            if playing {
                r.link.send(Command::Pause);
            }
            r.link.send(Command::Deactivate);
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        if let Some(c) = r.child.as_mut() {
            let _ = c.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(2), c.wait()).await;
        }
        drop(r);
        self.pid.store(0, Ordering::Relaxed);
        let mut l = lock(&self.live);
        l.connected = false;
        l.active = None;
    }

    pub fn device_id(&self) -> Option<String> {
        let run = self.run.try_lock().ok()?;
        let log = run.as_ref()?.log.as_ref()?;
        log.borrow().device_id.clone()
    }

    /// A per-track handle; nothing is sent until [`ExternalPlayback::play`].
    pub fn playback(self: &Arc<Self>, uri: String) -> SoloistPlayback {
        let (tx, _) = broadcast::channel(64);
        SoloistPlayback { mgr: self.clone(), id: self.next_handle.fetch_add(1, Ordering::Relaxed), uri, tx }
    }
}

pub struct SoloistPlayback {
    mgr: Arc<SoloistManager>,
    id: u64,
    uri: String,
    tx: broadcast::Sender<ExternalEvent>,
}

impl SoloistPlayback {
    /// Run `f` on our [`ActiveTrack`] if we are still the active handle.
    fn with_mine<T>(&self, f: impl FnOnce(&mut ActiveTrack) -> T) -> Option<T> {
        let mut l = lock(&self.mgr.live);
        l.active.as_mut().filter(|t| t.handle_id == self.id).map(f)
    }
}

#[async_trait]
impl ExternalPlayback for SoloistPlayback {
    async fn play(&self, position: Duration) -> Result<()> {
        self.mgr.ensure_ready().await?;
        let needs_activate = {
            let mut l = lock(&self.mgr.live);
            l.active = Some(ActiveTrack {
                handle_id: self.id,
                uri: self.uri.clone(),
                tx: self.tx.clone(),
                started: false,
                ended: false,
                pending_seek: Some(position.as_millis() as u64).filter(|p| *p > 0),
                duration_ms: 0,
            });
            !l.is_active
        };
        if needs_activate {
            self.mgr.send(Command::Activate).await?;
        }
        self.mgr.send(Command::Play(Some(self.uri.clone()))).await
    }

    async fn pause(&self) -> Result<()> {
        if self.with_mine(|_| ()).is_some() {
            self.mgr.send(Command::Pause).await?;
        }
        Ok(())
    }

    async fn resume(&self) -> Result<()> {
        match self.with_mine(|t| t.started && !t.ended) {
            Some(true) => self.mgr.send(Command::Play(None)).await,
            Some(false) => Ok(()),
            // another handle took over (or stopped) – start our track again
            None => self.play(Duration::ZERO).await,
        }
    }

    async fn seek(&self, position: Duration) -> Result<()> {
        let ms = position.as_millis() as u64;
        match self.with_mine(|t| {
            if t.started {
                true
            } else {
                t.pending_seek = Some(ms);
                false
            }
        }) {
            Some(true) => self.mgr.send(Command::Seek(ms)).await,
            _ => Ok(()),
        }
    }

    async fn set_volume(&self, volume: f32) -> Result<()> {
        let v = (volume.clamp(0.0, 1.0) * 100.0).round() as u8;
        self.mgr.settings.write().unwrap_or_else(|e| e.into_inner()).initial_volume = Some(v);
        // Not running yet: applied via `-i` at start.
        let _ = self.mgr.send(Command::SetVolume(v)).await;
        Ok(())
    }

    async fn stop(&self) -> Result<()> {
        let was_mine = {
            let mut l = lock(&self.mgr.live);
            if l.active.as_ref().is_some_and(|t| t.handle_id == self.id) {
                l.active = None;
                true
            } else {
                false
            }
        };
        if was_mine {
            let _ = self.mgr.send(Command::Pause).await;
        }
        Ok(())
    }

    fn subscribe(&self) -> broadcast::Receiver<ExternalEvent> {
        self.tx.subscribe()
    }

    fn audio_pid(&self) -> Option<u32> {
        self.mgr.pid()
    }

    fn info(&self) -> StreamInfo {
        StreamInfo { codec: "Spotify".into(), bitrate_kbps: None, sample_rate: None, lossless: false }
    }
}

#[cfg(test)]
mod tests;
