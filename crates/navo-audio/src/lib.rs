//! navo's playback engine: implements [`navo_core::PlayerControl`].
//!
//! * [`PlaybackSource::Stream`] – decoded with symphonia on a dedicated thread,
//!   resampled to the device rate (rubato), channel-mapped and pushed through
//!   a lock-free ring to the output callback (cpal / WASAPI).
//! * [`PlaybackSource::External`] – commands are forwarded to the
//!   [`ExternalPlayback`] on the tokio runtime; its events drive the snapshot.
//!
//! See `NOTES.md` for the threading model.

mod decode;
mod loopback;
mod output;
pub mod spectrum;

use decode::{DecodeCmd, DecodeCtx, DecodeEvent};
use navo_core::{
    ExternalEvent, ExternalPlayback, PlayState, PlaybackSource, PlayerControl, PlayerEvent, PlayerSnapshot,
    StreamInfo,
};
use output::{OutputHandle, OutputShared, Segment, SharedPort};
use spectrum::Analyzer;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

pub use output::volume_curve;

/// Engine construction options.
#[derive(Debug, Clone, Copy)]
pub struct EngineOptions {
    /// Initial volume 0.0..=1.0.
    pub volume: f32,
    /// Default number of visualizer bands (see [`Engine::bands`]).
    pub bands: usize,
}

impl Default for EngineOptions {
    fn default() -> Self {
        Self { volume: 0.7, bands: 48 }
    }
}

/// Sample rate / channels of the silent output.
const NULL_RATE: u32 = 48_000;
const NULL_CHANNELS: u16 = 2;
/// Monitor tick (state changes, end of track).
const TICK: Duration = Duration::from_millis(15);

enum Source {
    None,
    Stream { cmds: mpsc::Sender<DecodeCmd>, buffered: Arc<AtomicU32> },
    External { ext: Arc<dyn ExternalPlayback>, loopback: Option<loopback::Loopback> },
}

/// What the external player is doing, as far as we know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExtStatus {
    /// Not started yet (autoplay off) or waiting for the first event.
    Idle,
    Starting,
    Playing,
    Paused,
    Ended,
}

struct Inner {
    source: Source,
    /// Generation of the current `load`.
    track: u64,
    /// Newest generation (load or seek) – the segment we expect to hear.
    generation: u64,
    /// Position reported until the renderer reaches `generation`.
    target: Duration,
    want_playing: bool,
    opened: bool,
    ended: bool,
    failed: bool,
    duration: Option<Duration>,
    info: Option<StreamInfo>,
    volume: f32,
    last_state: PlayState,
    ext_status: ExtStatus,
    ext_anchor: Duration,
    ext_anchor_at: Instant,
}

struct Core {
    inner: Mutex<Inner>,
    shared: Arc<OutputShared>,
    port: SharedPort,
    events: broadcast::Sender<PlayerEvent>,
    decode_tx: mpsc::Sender<DecodeEvent>,
    generation: AtomicU64,
    analyzer: Mutex<Analyzer>,
    rt: tokio::runtime::Handle,
}

/// The playback engine. Cheap to share (`Arc`); all methods are non-blocking.
pub struct Engine {
    core: Arc<Core>,
    bands: usize,
    device_name: Option<String>,
    _output: OutputHandle,
    stop_monitor: Arc<AtomicBool>,
}

impl Engine {
    /// Opens the default output device. Without a device, falls back to a
    /// silent sink that still advances the clock in real time.
    pub fn new(rt: tokio::runtime::Handle, opts: EngineOptions) -> navo_core::Result<Arc<Engine>> {
        match output::start_cpal(opts.volume.clamp(0.0, 1.0)) {
            Ok((shared, handle, port)) => Ok(Self::build(rt, opts, shared, handle, port)),
            Err(e) => {
                tracing::warn!("no audio output ({e}); using a silent output");
                Ok(Self::new_null(rt, opts))
            }
        }
    }

    /// Always silent (tests, CI, servers). The clock still runs in real time.
    pub fn new_null(rt: tokio::runtime::Handle, opts: EngineOptions) -> Arc<Engine> {
        let shared = OutputShared::new(NULL_RATE, NULL_CHANNELS, opts.volume.clamp(0.0, 1.0));
        let (handle, port) = output::start_null(shared.clone());
        Self::build(rt, opts, shared, handle, port)
    }

    fn build(
        rt: tokio::runtime::Handle,
        opts: EngineOptions,
        shared: Arc<OutputShared>,
        output: OutputHandle,
        port: SharedPort,
    ) -> Arc<Engine> {
        let (events, _) = broadcast::channel(64);
        let (decode_tx, decode_rx) = mpsc::channel();
        let volume = opts.volume.clamp(0.0, 1.0);
        let core = Arc::new(Core {
            inner: Mutex::new(Inner {
                source: Source::None,
                track: 0,
                generation: 0,
                target: Duration::ZERO,
                want_playing: false,
                opened: false,
                ended: false,
                failed: false,
                duration: None,
                info: None,
                volume,
                last_state: PlayState::Stopped,
                ext_status: ExtStatus::Idle,
                ext_anchor: Duration::ZERO,
                ext_anchor_at: Instant::now(),
            }),
            shared,
            port,
            events,
            decode_tx,
            generation: AtomicU64::new(0),
            analyzer: Mutex::new(Analyzer::new()),
            rt,
        });
        let stop_monitor = Arc::new(AtomicBool::new(false));
        spawn_monitor(Arc::downgrade(&core), decode_rx, stop_monitor.clone());
        let device_name = output.device_name.clone();
        Arc::new(Engine { core, bands: opts.bands.max(1), device_name, _output: output, stop_monitor })
    }

    /// Name of the output device, `None` for the silent output.
    pub fn output_device_name(&self) -> Option<String> {
        self.device_name.clone()
    }

    /// Band count requested in [`EngineOptions`].
    pub fn bands(&self) -> usize {
        self.bands
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop_monitor.store(true, Ordering::Release);
        let mut inner = self.core.lock();
        self.core.stop_source(&mut inner);
    }
}

impl Core {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn next_gen(&self) -> u64 {
        let g = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        self.port.lock().unwrap_or_else(|e| e.into_inner()).set_min_gen(g);
        g
    }

    /// Silence the output (fade out) under a new generation.
    fn silence(&self, generation: u64) {
        let seg =
            Segment { generation, base: Duration::ZERO, ring: None, eof: Arc::new(AtomicBool::new(true)) };
        self.port.lock().unwrap_or_else(|e| e.into_inner()).send(seg);
    }

    fn emit(&self, ev: PlayerEvent) {
        let _ = self.events.send(ev);
    }

    /// Run an external command on the runtime; failures become `Error` events.
    fn ext_cmd<F, Fut>(self: &Arc<Self>, ext: &Arc<dyn ExternalPlayback>, f: F)
    where
        F: FnOnce(Arc<dyn ExternalPlayback>) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = navo_core::Result<()>> + Send + 'static,
    {
        let ext = ext.clone();
        let weak = Arc::downgrade(self);
        self.rt.spawn(async move {
            if let Err(e) = f(ext).await {
                tracing::warn!("external player command failed: {e}");
                if let Some(core) = weak.upgrade() {
                    core.emit(PlayerEvent::Error(e.to_string()));
                }
            }
        });
    }

    /// Drop the current source (decoder thread exits, external player stops).
    fn stop_source(self: &Arc<Self>, inner: &mut Inner) {
        match std::mem::replace(&mut inner.source, Source::None) {
            Source::None | Source::Stream { .. } => {}
            Source::External { ext, loopback } => {
                drop(loopback);
                self.ext_cmd(&ext, |e| async move { e.stop().await });
            }
        }
    }

    fn reset_track(&self, inner: &mut Inner, generation: u64, duration: Option<Duration>) {
        inner.track = generation;
        inner.generation = generation;
        inner.target = Duration::ZERO;
        inner.opened = false;
        inner.ended = false;
        inner.failed = false;
        inner.duration = duration;
        inner.info = None;
        inner.ext_status = ExtStatus::Idle;
        inner.ext_anchor = Duration::ZERO;
        inner.ext_anchor_at = Instant::now();
    }

    fn position(&self, inner: &Inner) -> Duration {
        let pos = match &inner.source {
            Source::None => Duration::ZERO,
            Source::Stream { .. } => {
                let (g, pos) = self.shared.position();
                if g == inner.generation { pos } else { inner.target }
            }
            Source::External { .. } => {
                if inner.ext_status == ExtStatus::Playing {
                    inner.ext_anchor + inner.ext_anchor_at.elapsed()
                } else {
                    inner.ext_anchor
                }
            }
        };
        match inner.duration {
            Some(d) => pos.min(d),
            None => pos,
        }
    }

    fn state(&self, inner: &Inner) -> PlayState {
        match &inner.source {
            Source::None => PlayState::Stopped,
            _ if inner.ended => PlayState::Stopped,
            _ if !inner.want_playing => PlayState::Paused,
            Source::Stream { .. } => {
                let current = self.shared.current_gen.load(Ordering::Acquire) == inner.generation;
                if current && self.shared.primed.load(Ordering::Acquire) {
                    PlayState::Playing
                } else {
                    PlayState::Loading
                }
            }
            Source::External { .. } => match inner.ext_status {
                ExtStatus::Playing => PlayState::Playing,
                ExtStatus::Paused => PlayState::Paused,
                ExtStatus::Ended => PlayState::Stopped,
                ExtStatus::Idle | ExtStatus::Starting => PlayState::Loading,
            },
        }
    }

    /// Emit `StateChanged` if the visible state changed.
    fn refresh(&self, inner: &mut Inner) {
        let st = self.state(inner);
        if st != inner.last_state {
            inner.last_state = st;
            self.emit(PlayerEvent::StateChanged(st));
        }
    }

    /// Periodic work: decoder events, end of track, state changes.
    fn tick(&self, events: &mut Vec<DecodeEvent>) {
        let mut inner = self.lock();
        for ev in events.drain(..) {
            match ev {
                DecodeEvent::Opened { track, duration, info } if track == inner.track => {
                    inner.opened = true;
                    if duration.is_some() {
                        inner.duration = duration;
                    }
                    inner.info = Some(info);
                }
                DecodeEvent::Seeked { track, generation, position } if track == inner.track => {
                    if generation == inner.generation {
                        inner.target = position;
                    }
                }
                DecodeEvent::Failed { track, message } if track == inner.track => {
                    inner.failed = true;
                    self.emit(PlayerEvent::Error(message));
                    if !inner.opened {
                        inner.ended = true;
                        inner.want_playing = false;
                        self.shared.playing.store(false, Ordering::Release);
                    }
                }
                _ => {}
            }
        }
        if matches!(inner.source, Source::Stream { .. })
            && !inner.ended
            && self.shared.drained_gen.load(Ordering::Acquire) == inner.generation
        {
            inner.ended = true;
            inner.want_playing = false;
            self.shared.playing.store(false, Ordering::Release);
            self.refresh(&mut inner);
            if !inner.failed {
                self.emit(PlayerEvent::TrackEnded);
            }
        }
        self.refresh(&mut inner);
    }

    fn on_external(&self, track: u64, ev: ExternalEvent) {
        let mut inner = self.lock();
        if inner.track != track || !matches!(inner.source, Source::External { .. }) {
            return;
        }
        let now = Instant::now();
        match ev {
            ExternalEvent::Playing { position } => {
                inner.ext_status = ExtStatus::Playing;
                inner.want_playing = true;
                inner.ext_anchor = position;
                inner.ext_anchor_at = now;
            }
            ExternalEvent::Paused { position } => {
                inner.ext_status = ExtStatus::Paused;
                inner.want_playing = false;
                inner.ext_anchor = position;
                inner.ext_anchor_at = now;
            }
            ExternalEvent::Position(position) => {
                inner.ext_anchor = position;
                inner.ext_anchor_at = now;
            }
            ExternalEvent::Ended => {
                if !inner.ended {
                    inner.ext_anchor = self.position(&inner);
                    inner.ext_status = ExtStatus::Ended;
                    inner.ended = true;
                    inner.want_playing = false;
                    self.refresh(&mut inner);
                    self.emit(PlayerEvent::TrackEnded);
                }
            }
            ExternalEvent::Error(msg) => self.emit(PlayerEvent::Error(msg)),
        }
        self.refresh(&mut inner);
    }
}

fn spawn_monitor(core: Weak<Core>, rx: mpsc::Receiver<DecodeEvent>, stop: Arc<AtomicBool>) {
    let res = std::thread::Builder::new().name("navo-player".into()).spawn(move || {
        let mut batch = Vec::new();
        loop {
            match rx.recv_timeout(TICK) {
                Ok(ev) => {
                    batch.push(ev);
                    while let Ok(ev) = rx.try_recv() {
                        batch.push(ev);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if stop.load(Ordering::Acquire) {
                return;
            }
            let Some(core) = core.upgrade() else { return };
            core.tick(&mut batch);
        }
    });
    if let Err(e) = res {
        tracing::error!("cannot start player monitor thread: {e}");
    }
}

impl Engine {
    fn load_stream(
        &self,
        inner: &mut Inner,
        src: navo_core::StreamSource,
        hint: Option<Duration>,
        autoplay: bool,
    ) {
        let core = &self.core;
        let generation = core.next_gen();
        core.stop_source(inner);
        core.silence(generation);
        core.reset_track(inner, generation, hint);
        inner.info = Some(src.info.clone());
        inner.want_playing = autoplay;
        core.shared.playing.store(autoplay, Ordering::Release);
        let (cmds, cmd_rx) = mpsc::channel();
        let buffered = Arc::new(AtomicU32::new(0f32.to_bits()));
        decode::spawn(DecodeCtx {
            source: src,
            generation,
            start: Duration::ZERO,
            shared: core.shared.clone(),
            port: core.port.clone(),
            cmds: cmd_rx,
            events: core.decode_tx.clone(),
            buffered: buffered.clone(),
        });
        inner.source = Source::Stream { cmds, buffered };
    }

    fn load_external(
        &self,
        inner: &mut Inner,
        ext: Arc<dyn ExternalPlayback>,
        hint: Option<Duration>,
        autoplay: bool,
    ) {
        let core = &self.core;
        let generation = core.next_gen();
        core.stop_source(inner);
        core.silence(generation);
        core.shared.playing.store(false, Ordering::Release);
        core.reset_track(inner, generation, hint);
        inner.opened = true;
        inner.info = Some(ext.info());
        inner.want_playing = autoplay;

        // Subscribe before starting so no event is missed.
        let mut rx = ext.subscribe();
        let weak = Arc::downgrade(core);
        core.rt.spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(ev) => match weak.upgrade() {
                        Some(core) => core.on_external(generation, ev),
                        None => return,
                    },
                    Err(broadcast::error::RecvError::Lagged(n)) => {
                        tracing::debug!("external events lagged by {n}");
                    }
                    Err(broadcast::error::RecvError::Closed) => return,
                }
            }
        });

        let volume = inner.volume;
        core.ext_cmd(&ext, move |e| async move { e.set_volume(volume).await });
        if autoplay {
            inner.ext_status = ExtStatus::Starting;
            core.ext_cmd(&ext, |e| async move { e.play(Duration::ZERO).await });
        }
        let loopback = ext.audio_pid().and_then(loopback::Loopback::start);
        inner.source = Source::External { ext, loopback };
    }
}

impl PlayerControl for Engine {
    fn load(&self, source: PlaybackSource, duration_hint: Option<Duration>, autoplay: bool) {
        let mut inner = self.core.lock();
        match source {
            PlaybackSource::Stream(src) => self.load_stream(&mut inner, src, duration_hint, autoplay),
            PlaybackSource::External(ext) => self.load_external(&mut inner, ext, duration_hint, autoplay),
        }
        if let Ok(mut a) = self.core.analyzer.lock() {
            a.reset();
        }
        self.core.refresh(&mut inner);
    }

    fn play(&self) {
        let core = &self.core;
        let mut inner = core.lock();
        match &inner.source {
            Source::None => return,
            Source::Stream { cmds, .. } => {
                if inner.ended {
                    if inner.failed && !inner.opened {
                        return;
                    }
                    // Replay from the start.
                    let generation = core.next_gen();
                    let _ = cmds.send(DecodeCmd::Seek { position: Duration::ZERO, generation });
                    inner.generation = generation;
                    inner.target = Duration::ZERO;
                    inner.ended = false;
                }
                inner.want_playing = true;
                core.shared.playing.store(true, Ordering::Release);
            }
            Source::External { ext, .. } => {
                let ext = ext.clone();
                let pos = if inner.ended { Duration::ZERO } else { core.position(&inner) };
                match inner.ext_status {
                    ExtStatus::Idle | ExtStatus::Ended => {
                        core.ext_cmd(&ext, move |e| async move { e.play(pos).await });
                        inner.ext_status = ExtStatus::Starting;
                    }
                    _ => {
                        core.ext_cmd(&ext, |e| async move { e.resume().await });
                        inner.ext_status = ExtStatus::Playing;
                    }
                }
                inner.ended = false;
                inner.want_playing = true;
                inner.ext_anchor = pos;
                inner.ext_anchor_at = Instant::now();
            }
        }
        core.refresh(&mut inner);
    }

    fn pause(&self) {
        let core = &self.core;
        let mut inner = core.lock();
        if inner.ended {
            return;
        }
        match &inner.source {
            Source::None => return,
            Source::Stream { .. } => {
                core.shared.playing.store(false, Ordering::Release);
            }
            Source::External { ext, .. } => {
                let ext = ext.clone();
                if matches!(inner.ext_status, ExtStatus::Playing | ExtStatus::Starting) {
                    core.ext_cmd(&ext, |e| async move { e.pause().await });
                }
                inner.ext_anchor = core.position(&inner);
                inner.ext_anchor_at = Instant::now();
                if inner.ext_status != ExtStatus::Idle {
                    inner.ext_status = ExtStatus::Paused;
                }
            }
        }
        inner.want_playing = false;
        core.refresh(&mut inner);
    }

    fn toggle(&self) {
        let playing = {
            let inner = self.core.lock();
            inner.want_playing && !inner.ended
        };
        if playing { self.pause() } else { self.play() }
    }

    fn stop(&self) {
        let core = &self.core;
        let mut inner = core.lock();
        let generation = core.next_gen();
        core.stop_source(&mut inner);
        core.silence(generation);
        core.shared.playing.store(false, Ordering::Release);
        core.reset_track(&mut inner, generation, None);
        inner.want_playing = false;
        core.refresh(&mut inner);
    }

    fn seek(&self, position: Duration) {
        let core = &self.core;
        let mut inner = core.lock();
        let position = match inner.duration {
            Some(d) => position.min(d),
            None => position,
        };
        match &inner.source {
            Source::None => return,
            Source::Stream { cmds, .. } => {
                if inner.failed && !inner.opened {
                    return;
                }
                let generation = core.next_gen();
                if cmds.send(DecodeCmd::Seek { position, generation }).is_err() {
                    return;
                }
                inner.generation = generation;
                inner.target = position;
                inner.ended = false;
            }
            Source::External { ext, .. } => {
                let ext = ext.clone();
                core.ext_cmd(&ext, move |e| async move { e.seek(position).await });
                inner.ext_anchor = position;
                inner.ext_anchor_at = Instant::now();
                if inner.ended {
                    inner.ended = false;
                    inner.ext_status = ExtStatus::Paused;
                }
            }
        }
        core.refresh(&mut inner);
    }

    fn set_volume(&self, volume: f32) {
        let volume = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 0.0 };
        let core = &self.core;
        let mut inner = core.lock();
        inner.volume = volume;
        core.shared.set_volume(volume);
        if let Source::External { ext, .. } = &inner.source {
            let ext = ext.clone();
            core.ext_cmd(&ext, move |e| async move { e.set_volume(volume).await });
        }
    }

    fn snapshot(&self) -> PlayerSnapshot {
        let inner = self.core.lock();
        let buffered = match &inner.source {
            Source::None => 0.0,
            Source::Stream { buffered, .. } => f32::from_bits(buffered.load(Ordering::Relaxed)),
            Source::External { .. } => 1.0,
        };
        PlayerSnapshot {
            state: self.core.state(&inner),
            position: self.core.position(&inner),
            duration: inner.duration,
            volume: inner.volume,
            info: inner.info.clone(),
            buffered,
        }
    }

    fn spectrum(&self, bands: &mut [f32]) {
        let inner = self.core.lock();
        let tap = match &inner.source {
            Source::External { loopback, .. } => loopback.as_ref().map(|l| l.tap.clone()),
            _ => Some(self.core.shared.tap.clone()),
        };
        drop(inner);
        let mut analyzer = self.core.analyzer.lock().unwrap_or_else(|e| e.into_inner());
        analyzer.compute(tap.as_deref(), bands);
    }

    fn subscribe(&self) -> broadcast::Receiver<PlayerEvent> {
        self.core.events.subscribe()
    }
}
