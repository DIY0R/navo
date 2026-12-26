//! The WebSocket connection to a running Soloist, the live player state it
//! maintains, and the translation of Soloist events into [`ExternalEvent`]s
//! for the track navo is currently playing.

use super::protocol::{Anchor, Command, Entity, Event, Status, now_ms, parse_event};
use futures_util::{SinkExt, StreamExt};
use navo_core::ExternalEvent;
use navo_core::tr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::{Notify, broadcast, mpsc};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;

/// A paused track this close to its end counts as finished.
const END_TOLERANCE_MS: u64 = 1500;
/// Consecutive failed connection attempts before the link gives up.
const MAX_CONNECT_FAILURES: u32 = 20;

/// The track navo asked Soloist to play.
#[derive(Debug)]
pub struct ActiveTrack {
    pub handle_id: u64,
    pub uri: String,
    pub tx: broadcast::Sender<ExternalEvent>,
    /// Soloist reported this uri as the current item after our `play`.
    pub started: bool,
    pub ended: bool,
    pub pending_seek: Option<u64>,
    pub duration_ms: u64,
}

#[derive(Debug, Default)]
pub struct Live {
    pub connected: bool,
    /// `None` until the first `auth_state` arrives.
    pub logged_in: Option<bool>,
    pub is_active: bool,
    pub status: Status,
    pub item: Option<Entity>,
    pub anchor: Option<Anchor>,
    pub volume: Option<u8>,
    pub active: Option<ActiveTrack>,
    pub last_error: Option<String>,
    /// Link task has stopped for good (process gone).
    pub closed: bool,
}

impl Live {
    pub fn position_ms(&self) -> u64 {
        self.anchor.map(|a| a.at(now_ms())).unwrap_or(0)
    }

    fn item_uri(&self) -> Option<&str> {
        self.item.as_ref().map(|i| i.uri.as_str())
    }

    /// Apply one event. Returns commands to send back to Soloist.
    pub fn apply(&mut self, ev: Event) -> Vec<Command> {
        let mut out = Vec::new();
        match ev {
            Event::AuthState { logged_in, is_active } => {
                self.logged_in = Some(logged_in);
                self.is_active = is_active;
            }
            Event::PlaybackState { status, item, position, volume, is_active } => {
                self.is_active = is_active;
                if volume.is_some() {
                    self.volume = volume;
                }
                if position.is_some() {
                    self.anchor = position;
                }
                // a playback_state implies a stored session
                self.logged_in = Some(true);
                self.item = item;
                self.on_item(&mut out);
                self.status = status;
                self.on_status(&mut out);
            }
            Event::PositionSync(a) => {
                self.anchor = Some(a);
                let pos = a.at(now_ms());
                if let Some(t) = self.active.as_ref().filter(|t| t.started && !t.ended) {
                    let _ = t.tx.send(ExternalEvent::Position(Duration::from_millis(pos)));
                }
            }
            Event::TrackChanged(item) => {
                self.item = item;
                self.on_item(&mut out);
            }
            Event::PlaybackChanged(s) => {
                self.status = s;
                self.on_status(&mut out);
            }
            Event::VolumeChanged(v) => self.volume = Some(v),
            Event::DeviceChanged { is_active } => self.is_active = is_active,
            Event::Error(msg) => {
                tracing::warn!("soloist: {msg}");
                if msg.contains("authentication") {
                    self.logged_in = Some(false);
                }
                if let Some(t) = &self.active {
                    let _ = t.tx.send(ExternalEvent::Error(format!("Soloist: {msg}")));
                }
                self.last_error = Some(msg);
            }
            Event::CommandResult(_) | Event::Other(_) => {}
        }
        out
    }

    fn on_item(&mut self, out: &mut Vec<Command>) {
        let uri = self.item_uri().map(str::to_string);
        let duration = self.item.as_ref().and_then(|i| i.duration_ms);
        let Some(t) = self.active.as_mut().filter(|t| !t.ended) else { return };
        if uri.as_deref() == Some(t.uri.as_str()) {
            if !t.started {
                t.started = true;
                if let Some(d) = duration {
                    t.duration_ms = d;
                }
                if let Some(p) = t.pending_seek.take() {
                    out.push(Command::Seek(p));
                }
            }
        } else if t.started {
            // Soloist moved on (autoplay / its own queue): our track is over.
            t.ended = true;
            let _ = t.tx.send(ExternalEvent::Ended);
            out.push(Command::Pause);
        }
    }

    fn on_status(&mut self, out: &mut Vec<Command>) {
        let pos = self.position_ms();
        let status = self.status;
        let item_matches = {
            let uri = self.item_uri().map(str::to_string);
            self.active.as_ref().is_some_and(|t| uri.as_deref() == Some(t.uri.as_str()))
        };
        let Some(t) = self.active.as_mut().filter(|t| !t.ended) else { return };
        if !t.started {
            // Replaying the track that is already loaded: no track_changed comes.
            if status == Status::Playing && item_matches {
                t.started = true;
                if let Some(p) = t.pending_seek.take() {
                    out.push(Command::Seek(p));
                }
            } else {
                return;
            }
        }
        let at = Duration::from_millis(pos);
        match status {
            Status::Playing => {
                let _ = t.tx.send(ExternalEvent::Playing { position: at });
            }
            Status::Paused if t.duration_ms > 0 && pos + END_TOLERANCE_MS >= t.duration_ms => {
                t.ended = true;
                let _ = t.tx.send(ExternalEvent::Ended);
            }
            Status::Paused => {
                let _ = t.tx.send(ExternalEvent::Paused { position: at });
            }
            Status::Idle => {
                t.ended = true;
                let _ = t.tx.send(ExternalEvent::Ended);
            }
            Status::Buffering => {}
        }
    }

    /// Periodic position report while our track plays.
    fn tick(&self) {
        if self.status != Status::Playing {
            return;
        }
        if let Some(t) = self.active.as_ref().filter(|t| t.started && !t.ended) {
            let _ = t.tx.send(ExternalEvent::Position(Duration::from_millis(self.position_ms())));
        }
    }
}

pub type SharedLive = Arc<(Mutex<Live>, Notify)>;

pub fn lock(live: &SharedLive) -> MutexGuard<'_, Live> {
    live.0.lock().unwrap_or_else(|e| e.into_inner())
}

/// Wait until `cond` holds or `timeout` passes. Returns the final `cond`.
pub async fn wait_until(live: &SharedLive, timeout: Duration, cond: impl Fn(&Live) -> bool) -> bool {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let notified = live.1.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        {
            let l = lock(live);
            if cond(&l) {
                return true;
            }
            if l.closed {
                return false;
            }
        }
        if tokio::time::timeout_at(deadline, notified).await.is_err() {
            return cond(&lock(live));
        }
    }
}

/// Handle to the connection task.
pub struct Link {
    pub cmd_tx: mpsc::UnboundedSender<Command>,
    task: JoinHandle<()>,
}

impl Link {
    pub fn send(&self, cmd: Command) -> bool {
        self.cmd_tx.send(cmd).is_ok()
    }
    pub fn is_finished(&self) -> bool {
        self.task.is_finished()
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Connect to `ws://127.0.0.1:{port}` and keep the connection up
/// (reconnecting) until the process goes away.
pub fn spawn_link(port: u16, live: SharedLive) -> Link {
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let task = tokio::spawn(run(port, live, cmd_rx));
    Link { cmd_tx, task }
}

async fn run(port: u16, live: SharedLive, mut cmd_rx: mpsc::UnboundedReceiver<Command>) {
    let url = format!("ws://127.0.0.1:{port}");
    let mut failures = 0u32;
    loop {
        let ws = match tokio_tungstenite::connect_async(url.as_str()).await {
            Ok((ws, _)) => {
                failures = 0;
                ws
            }
            Err(e) => {
                failures += 1;
                if failures >= MAX_CONNECT_FAILURES {
                    tracing::warn!("soloist: giving up on {url}: {e}");
                    break;
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
                continue;
            }
        };
        tracing::debug!("soloist: connected to {url}");
        {
            let mut l = lock(&live);
            l.connected = true;
        }
        live.1.notify_waiters();
        let (mut sink, mut stream) = ws.split();
        let mut ticker = tokio::time::interval(Duration::from_millis(500));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut commands_closed = false;
        loop {
            tokio::select! {
                msg = stream.next() => match msg {
                    Some(Ok(Message::Text(text))) => {
                        let Some(ev) = parse_event(text.as_str()) else {
                            tracing::debug!("soloist: unparsed message");
                            continue;
                        };
                        let replies = lock(&live).apply(ev);
                        live.1.notify_waiters();
                        for c in replies {
                            if sink.send(Message::text(c.to_json())).await.is_err() {
                                break;
                            }
                        }
                    }
                    Some(Ok(Message::Ping(p))) => {
                        let _ = sink.send(Message::Pong(p)).await;
                    }
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    Some(Ok(_)) => {}
                },
                cmd = cmd_rx.recv(), if !commands_closed => match cmd {
                    Some(c) => {
                        tracing::trace!("soloist <- {:?}", c);
                        if sink.send(Message::text(c.to_json())).await.is_err() {
                            break;
                        }
                    }
                    None => commands_closed = true,
                },
                _ = ticker.tick() => lock(&live).tick(),
            }
        }
        {
            let mut l = lock(&live);
            l.connected = false;
        }
        live.1.notify_waiters();
        if commands_closed {
            break;
        }
        tracing::debug!("soloist: connection lost, reconnecting");
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let mut l = lock(&live);
    l.connected = false;
    l.closed = true;
    if let Some(t) = l.active.as_ref().filter(|t| !t.ended) {
        let _ = t.tx.send(ExternalEvent::Error(
            tr!("Soloist недоступен", "Soloist unavailable", "Soloist mavjud emas").into(),
        ));
    }
    drop(l);
    live.1.notify_waiters();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_active(uri: &str) -> (Live, broadcast::Receiver<ExternalEvent>) {
        let (tx, rx) = broadcast::channel(32);
        let live = Live {
            logged_in: Some(true),
            active: Some(ActiveTrack {
                handle_id: 1,
                uri: uri.into(),
                tx,
                started: false,
                ended: false,
                pending_seek: Some(5000),
                duration_ms: 0,
            }),
            ..Live::default()
        };
        (live, rx)
    }

    fn track(uri: &str, dur: u64) -> Option<Entity> {
        Some(Entity {
            uri: uri.into(),
            entity_type: "track".into(),
            duration_ms: Some(dur),
            ..Entity::default()
        })
    }

    #[test]
    fn start_seek_end_by_track_change() {
        let (mut l, mut rx) = with_active("spotify:track:a");
        // stale event for the previous track is ignored
        assert!(l.apply(Event::TrackChanged(track("spotify:track:old", 1000))).is_empty());
        assert_eq!(
            l.apply(Event::TrackChanged(track("spotify:track:a", 200_000))),
            vec![Command::Seek(5000)]
        );
        l.apply(Event::PositionSync(Anchor { position_ms: 5000, timestamp_ms: now_ms(), speed: 1.0 }));
        l.apply(Event::PlaybackChanged(Status::Playing));
        assert!(matches!(rx.try_recv(), Ok(ExternalEvent::Position(_))));
        assert!(matches!(rx.try_recv(), Ok(ExternalEvent::Playing { .. })));
        // autoplay moves on → Ended + pause
        assert_eq!(l.apply(Event::TrackChanged(track("spotify:track:b", 1000))), vec![Command::Pause]);
        assert_eq!(rx.try_recv(), Ok(ExternalEvent::Ended));
        // nothing more after the end
        l.apply(Event::PlaybackChanged(Status::Paused));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn end_by_pause_at_the_end_and_idle() {
        let (mut l, mut rx) = with_active("spotify:track:a");
        l.apply(Event::TrackChanged(track("spotify:track:a", 10_000)));
        l.apply(Event::PositionSync(Anchor { position_ms: 3000, timestamp_ms: now_ms(), speed: 0.0 }));
        l.apply(Event::PlaybackChanged(Status::Paused));
        let _ = rx.try_recv();
        assert!(matches!(rx.try_recv(), Ok(ExternalEvent::Paused { .. })));
        l.apply(Event::PositionSync(Anchor { position_ms: 9_800, timestamp_ms: now_ms(), speed: 0.0 }));
        let _ = rx.try_recv();
        l.apply(Event::PlaybackChanged(Status::Paused));
        assert_eq!(rx.try_recv(), Ok(ExternalEvent::Ended));

        let (mut l, mut rx) = with_active("spotify:track:a");
        l.apply(Event::TrackChanged(track("spotify:track:a", 10_000)));
        l.apply(Event::PlaybackChanged(Status::Idle));
        assert_eq!(rx.try_recv(), Ok(ExternalEvent::Ended));
    }

    #[test]
    fn replay_same_track_starts_on_playing() {
        let (mut l, mut rx) = with_active("spotify:track:a");
        l.item = track("spotify:track:a", 10_000);
        assert_eq!(l.apply(Event::PlaybackChanged(Status::Playing)), vec![Command::Seek(5000)]);
        assert!(matches!(rx.try_recv(), Ok(ExternalEvent::Playing { .. })));
    }

    #[test]
    fn auth_error_marks_logged_out() {
        let (mut l, mut rx) = with_active("spotify:track:a");
        l.apply(Event::Error("command requires authentication".into()));
        assert_eq!(l.logged_in, Some(false));
        assert!(matches!(rx.try_recv(), Ok(ExternalEvent::Error(_))));
    }
}
