//! Playback by remote-controlling an official Spotify app over Spotify
//! Connect (Web API player endpoints). Sound comes from that app.

use crate::api::WebApi;
use crate::dto::Device;
use async_trait::async_trait;
use navo_core::tr;
use navo_core::{Error, ExternalEvent, ExternalPlayback, Result, StreamInfo};
use serde_json::json;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

const POLL_EVERY: Duration = Duration::from_secs(1);
/// How long to wait for the device to report our track after `play`.
const START_GRACE: Duration = Duration::from_secs(10);
/// "Near the end" window for detecting a finished track.
const END_WINDOW_MS: u64 = 4000;

/// Prefer the active device, then a computer, then anything controllable.
pub fn choose_device(devices: &[Device]) -> Option<&Device> {
    let usable = |d: &&Device| !d.is_restricted && d.id.is_some();
    devices
        .iter()
        .filter(usable)
        .find(|d| d.is_active)
        .or_else(|| devices.iter().filter(usable).find(|d| d.kind.eq_ignore_ascii_case("computer")))
        .or_else(|| devices.iter().find(usable))
}

#[derive(Debug, Default)]
struct PollState {
    started: bool,
    ended: bool,
    playing: Option<bool>,
    last_progress: u64,
    play_sent_at: Option<Instant>,
}

struct Inner {
    api: Arc<WebApi>,
    track_id: String,
    uri: String,
    duration_ms: u64,
    tx: broadcast::Sender<ExternalEvent>,
    device: Mutex<Option<String>>,
    state: Mutex<PollState>,
    poller: Mutex<Option<JoinHandle<()>>>,
}

impl Inner {
    fn device(&self) -> Option<String> {
        self.device.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn state(&self) -> std::sync::MutexGuard<'_, PollState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub struct ConnectPlayback {
    inner: Arc<Inner>,
}

impl ConnectPlayback {
    pub fn new(api: Arc<WebApi>, track_id: String, uri: String, duration_ms: u64) -> Self {
        let (tx, _) = broadcast::channel(64);
        Self {
            inner: Arc::new(Inner {
                api,
                track_id,
                uri,
                duration_ms,
                tx,
                device: Mutex::new(None),
                state: Mutex::new(PollState::default()),
                poller: Mutex::new(None),
            }),
        }
    }

    async fn pick_device(&self) -> Result<String> {
        let devices = self.inner.api.devices().await?;
        let d = choose_device(&devices).and_then(|d| d.id.clone()).ok_or_else(|| {
            Error::NeedsSetup(
                tr!("откройте приложение Spotify на этом компьютере — navo управляет им через Spotify Connect", "open the Spotify app on this computer — navo controls it through Spotify Connect", "şu kompyuterda Spotify ilovasini oçing — navo uni Spotify Connect orqali boşqaradi")
                    .into(),
            )
        })?;
        *self.inner.device.lock().unwrap_or_else(|e| e.into_inner()) = Some(d.clone());
        Ok(d)
    }

    fn restart_poller(&self) {
        let weak = Arc::downgrade(&self.inner);
        let task = tokio::spawn(poll_loop(weak));
        if let Some(old) = self.inner.poller.lock().unwrap_or_else(|e| e.into_inner()).replace(task) {
            old.abort();
        }
    }

    fn stop_poller(&self) {
        if let Some(t) = self.inner.poller.lock().unwrap_or_else(|e| e.into_inner()).take() {
            t.abort();
        }
    }

    async fn put(&self, path: &str, query: &[(&str, String)], body: Option<serde_json::Value>) -> Result<()> {
        let device = self.inner.device();
        self.inner.api.player_put(path, device.as_deref(), query, body).await
    }
}

impl Drop for ConnectPlayback {
    fn drop(&mut self) {
        self.stop_poller();
    }
}

async fn poll_loop(weak: Weak<Inner>) {
    let mut errors = 0u32;
    loop {
        tokio::time::sleep(POLL_EVERY).await;
        let Some(inner) = weak.upgrade() else { return };
        let state = match inner.api.player_state().await {
            Ok(s) => {
                errors = 0;
                s
            }
            Err(Error::NotLoggedIn) => {
                let _ = inner.tx.send(ExternalEvent::Error(
                    tr!(
                        "Spotify: нужно войти заново",
                        "Spotify: sign in again",
                        "Spotify: qayta kiriş kerak"
                    )
                    .into(),
                ));
                return;
            }
            Err(e) => {
                errors += 1;
                tracing::debug!("spotify connect: poll failed: {e}");
                if errors == 10 {
                    let _ = inner.tx.send(ExternalEvent::Error(e.to_string()));
                }
                continue;
            }
        };
        let mut pause_device = false;
        {
            let mut st = inner.state();
            if st.ended {
                return;
            }
            let ours = state.as_ref().and_then(|s| s.item_id()).as_deref() == Some(inner.track_id.as_str());
            let in_grace = st.play_sent_at.is_some_and(|t| t.elapsed() < START_GRACE);
            let duration = state
                .as_ref()
                .and_then(|s| s.item_duration_ms())
                .filter(|_| ours)
                .unwrap_or(inner.duration_ms);
            match &state {
                Some(s) if ours => {
                    let progress = s.progress_ms.unwrap_or(0);
                    let near_end = duration > 0 && st.last_progress + END_WINDOW_MS >= duration;
                    if st.started
                        && !s.is_playing
                        && near_end
                        && (progress == 0 || progress + 1500 >= duration)
                    {
                        st.ended = true;
                    } else if st.started
                        && s.is_playing
                        && near_end
                        && progress + END_WINDOW_MS < st.last_progress
                    {
                        // jumped back to the start while playing: repeat-one on the device
                        st.ended = true;
                        pause_device = true;
                    } else {
                        st.started = true;
                        let at = Duration::from_millis(progress);
                        if st.playing != Some(s.is_playing) {
                            st.playing = Some(s.is_playing);
                            let ev = if s.is_playing {
                                ExternalEvent::Playing { position: at }
                            } else {
                                ExternalEvent::Paused { position: at }
                            };
                            let _ = inner.tx.send(ev);
                        }
                        let _ = inner.tx.send(ExternalEvent::Position(at));
                        st.last_progress = progress;
                    }
                }
                _ if !st.started && in_grace => {}
                _ if !st.started => {
                    let _ = inner.tx.send(ExternalEvent::Error(
                        tr!(
                            "Spotify не начал воспроизведение",
                            "Spotify did not start playback",
                            "Spotify ijroni boşlamadi"
                        )
                        .into(),
                    ));
                    return;
                }
                // another track (autoplay / user) or nothing at all
                Some(_) => {
                    st.ended = true;
                    pause_device = state.as_ref().is_some_and(|s| s.is_playing);
                }
                None => st.ended = true,
            }
            if st.ended {
                let _ = inner.tx.send(ExternalEvent::Ended);
            }
        }
        if pause_device {
            let device = inner.device();
            let _ = inner.api.player_put("/me/player/pause", device.as_deref(), &[], None).await;
        }
        if inner.state().ended {
            return;
        }
    }
}

#[async_trait]
impl ExternalPlayback for ConnectPlayback {
    async fn play(&self, position: Duration) -> Result<()> {
        let device = match self.inner.device() {
            Some(d) => d,
            None => self.pick_device().await?,
        };
        {
            let mut st = self.inner.state();
            *st = PollState { play_sent_at: Some(Instant::now()), ..PollState::default() };
        }
        let body = json!({ "uris": [self.inner.uri], "position_ms": position.as_millis() as u64 });
        let res = self.inner.api.player_put("/me/player/play", Some(&device), &[], Some(body.clone())).await;
        if let Err(Error::NotFound) = res {
            // the remembered device went away – pick again once
            let device = self.pick_device().await?;
            self.inner.api.player_put("/me/player/play", Some(&device), &[], Some(body)).await?;
        } else {
            res?;
        }
        self.restart_poller();
        Ok(())
    }

    async fn pause(&self) -> Result<()> {
        self.put("/me/player/pause", &[], None).await
    }

    async fn resume(&self) -> Result<()> {
        if self.inner.state().ended {
            return self.play(Duration::ZERO).await;
        }
        self.put("/me/player/play", &[], None).await
    }

    async fn seek(&self, position: Duration) -> Result<()> {
        self.inner.state().last_progress = position.as_millis() as u64;
        self.put("/me/player/seek", &[("position_ms", position.as_millis().to_string())], None).await
    }

    async fn set_volume(&self, volume: f32) -> Result<()> {
        let v = (volume.clamp(0.0, 1.0) * 100.0).round() as u32;
        match self.put("/me/player/volume", &[("volume_percent", v.to_string())], None).await {
            // some devices (phones) refuse remote volume – not fatal
            Err(Error::Api(m)) => {
                tracing::debug!("spotify connect: volume refused: {m}");
                Ok(())
            }
            other => other,
        }
    }

    async fn stop(&self) -> Result<()> {
        self.stop_poller();
        let was_running = {
            let mut st = self.inner.state();
            let running = st.started && !st.ended;
            st.ended = true;
            running
        };
        if was_running {
            let _ = self.pause().await;
        }
        Ok(())
    }

    fn subscribe(&self) -> broadcast::Receiver<ExternalEvent> {
        self.inner.tx.subscribe()
    }

    fn info(&self) -> StreamInfo {
        StreamInfo { codec: "Spotify Connect".into(), bitrate_kbps: None, sample_rate: None, lossless: false }
    }
}
