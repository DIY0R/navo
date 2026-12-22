//! Output side: the real-time [`Renderer`] and the devices that drive it.
//!
//! Decoded, resampled, channel-mapped PCM arrives in *segments*: one
//! single-producer/single-consumer ring per "continuous run" of audio (a
//! track from its start, or from a seek target). Seeking or loading creates a
//! new segment, which flushes the old ring implicitly — the renderer fades the
//! old one out over a few milliseconds, swaps, and fades the new one in.
//!
//! The renderer never locks or allocates: segments are handed over through a
//! small rtrb queue and returned through another one so they are dropped
//! outside the audio thread.

use crate::spectrum::SampleTap;
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Fade length for pause/resume/seek, in seconds.
const FADE_SECS: f32 = 0.012;
/// Volume smoothing time constant, in seconds.
const VOLUME_SECS: f32 = 0.03;
/// Audio buffered before a segment starts playing (and after an underrun).
pub const PRIME_SECS: f32 = 0.4;
/// Ring capacity per segment.
pub const RING_SECS: f32 = 2.0;

/// Perceptual volume curve: UI 0..1 → linear amplitude.
pub fn volume_curve(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    v * v * v
}

/// A continuous run of PCM at the device rate/channel count.
pub struct Segment {
    pub generation: u64,
    /// Track position of the first frame in the ring.
    pub base: Duration,
    /// `None` = stop: fade out and go silent.
    pub ring: Option<Consumer<f32>>,
    /// Set by the decoder when it has pushed the last sample of the stream.
    pub eof: Arc<AtomicBool>,
}

/// State the renderer publishes for the control side.
pub struct OutputShared {
    pub rate: u32,
    pub channels: u16,
    /// Linear amplitude (curve already applied), f32 bits.
    volume: AtomicU32,
    /// User wants sound (not paused).
    pub playing: AtomicBool,
    /// Generation of the segment the renderer is playing.
    pub current_gen: AtomicU64,
    base_us: AtomicU64,
    played_frames: AtomicU64,
    /// Current segment has enough data buffered and is being played.
    pub primed: AtomicBool,
    /// Generation whose segment played to its natural end.
    pub drained_gen: AtomicU64,
    /// Pre-volume PCM for the visualizer.
    pub tap: Arc<SampleTap>,
}

impl OutputShared {
    pub fn new(rate: u32, channels: u16, volume: f32) -> Arc<Self> {
        Arc::new(Self {
            rate,
            channels,
            volume: AtomicU32::new(volume_curve(volume).to_bits()),
            playing: AtomicBool::new(false),
            current_gen: AtomicU64::new(0),
            base_us: AtomicU64::new(0),
            played_frames: AtomicU64::new(0),
            primed: AtomicBool::new(false),
            drained_gen: AtomicU64::new(0),
            tap: SampleTap::new(rate),
        })
    }

    pub fn set_volume(&self, v: f32) {
        self.volume.store(volume_curve(v).to_bits(), Ordering::Relaxed);
    }

    /// `(generation, position)` of what is audible right now.
    pub fn position(&self) -> (u64, Duration) {
        loop {
            let g = self.current_gen.load(Ordering::Acquire);
            let base = self.base_us.load(Ordering::Acquire);
            let frames = self.played_frames.load(Ordering::Acquire);
            if self.current_gen.load(Ordering::Acquire) == g {
                let us = base + frames * 1_000_000 / u64::from(self.rate.max(1));
                return (g, Duration::from_micros(us));
            }
        }
    }

    pub fn prime_samples(&self) -> usize {
        (self.rate as f32 * PRIME_SECS) as usize * self.channels as usize
    }

    pub fn ring_samples(&self) -> usize {
        (self.rate as f32 * RING_SECS) as usize * self.channels as usize
    }
}

/// Non-real-time end of the segment hand-over.
pub struct SegmentPort {
    tx: Producer<Segment>,
    trash: Consumer<Segment>,
    /// Segments older than this are stale (a newer load/seek happened).
    min_gen: u64,
}

impl SegmentPort {
    /// Raise the minimum accepted generation (call when a new load/seek is issued).
    pub fn set_min_gen(&mut self, g: u64) {
        self.min_gen = self.min_gen.max(g);
    }

    /// Hand a segment to the renderer. Stale segments are dropped.
    pub fn send(&mut self, seg: Segment) -> bool {
        while self.trash.pop().is_ok() {}
        if seg.generation < self.min_gen {
            return false;
        }
        match self.tx.push(seg) {
            Ok(()) => true,
            Err(_) => {
                tracing::warn!("segment queue full, dropping segment");
                false
            }
        }
    }
}

pub type SharedPort = Arc<Mutex<SegmentPort>>;

/// Create a ring for a new segment.
pub fn segment_ring(shared: &OutputShared) -> (Producer<f32>, Consumer<f32>) {
    RingBuffer::new(shared.ring_samples())
}

/// The real-time part. Owned by the device callback (or the null clock).
pub struct Renderer {
    shared: Arc<OutputShared>,
    rx: Consumer<Segment>,
    trash: Producer<Segment>,
    current: Option<Segment>,
    pending: Option<Segment>,
    primed: bool,
    ended: bool,
    gain: f32,
    vol: f32,
    fade_step: f32,
    vol_coef: f32,
    prime_samples: usize,
}

pub fn renderer(shared: Arc<OutputShared>) -> (Renderer, SharedPort) {
    let (tx, rx) = RingBuffer::new(16);
    let (trash_tx, trash_rx) = RingBuffer::new(32);
    let rate = shared.rate.max(1) as f32;
    let r = Renderer {
        rx,
        trash: trash_tx,
        current: None,
        pending: None,
        primed: false,
        ended: false,
        gain: 0.0,
        vol: f32::from_bits(shared.volume.load(Ordering::Relaxed)),
        fade_step: 1.0 / (rate * FADE_SECS),
        vol_coef: 1.0 - (-1.0 / (rate * VOLUME_SECS)).exp(),
        prime_samples: shared.prime_samples(),
        shared,
    };
    let port = SegmentPort { tx, trash: trash_rx, min_gen: 0 };
    (r, Arc::new(Mutex::new(port)))
}

impl Renderer {
    fn discard(&mut self, seg: Segment) {
        // Hand back for dropping off the audio thread; if that queue is full,
        // dropping here is still correct, just not allocation-free.
        let _ = self.trash.push(seg);
    }

    fn switch_to_pending(&mut self) {
        if let Some(next) = self.pending.take() {
            if let Some(old) = self.current.take() {
                self.discard(old);
            }
            self.primed = false;
            self.ended = false;
            self.shared.primed.store(false, Ordering::Release);
            self.shared.played_frames.store(0, Ordering::Release);
            self.shared.base_us.store(next.base.as_micros() as u64, Ordering::Release);
            self.shared.current_gen.store(next.generation, Ordering::Release);
            self.current = Some(next);
        }
    }

    /// Fill `out` (interleaved, device channel count) with audio.
    pub fn render(&mut self, out: &mut [f32]) {
        while let Ok(seg) = self.rx.pop() {
            if let Some(old) = self.pending.replace(seg) {
                self.discard(old);
            }
        }
        let ch = self.shared.channels.max(1) as usize;
        let playing = self.shared.playing.load(Ordering::Relaxed);
        let target_vol = f32::from_bits(self.shared.volume.load(Ordering::Relaxed));
        let tap = self.shared.tap.clone();

        // Swap immediately when nothing audible is going on.
        if self.pending.is_some() && (self.gain <= 0.0 || !self.primed) {
            self.switch_to_pending();
        }

        self.check_primed();

        let mut played: u64 = 0;
        for frame in out.chunks_mut(ch) {
            if self.pending.is_some() && self.gain <= 0.0 {
                self.flush_played(&mut played);
                self.switch_to_pending();
                self.check_primed();
            }
            let want = playing && self.primed && self.pending.is_none();
            let target_gain = if want { 1.0 } else { 0.0 };
            if self.gain < target_gain {
                self.gain = (self.gain + self.fade_step).min(1.0);
            } else if self.gain > target_gain {
                self.gain = (self.gain - self.fade_step).max(0.0);
            }
            self.vol += (target_vol - self.vol) * self.vol_coef;

            let audible = self.primed && (want || self.gain > 0.0);
            let mut got = false;
            if audible && let Some(ring) = self.current.as_mut().and_then(|s| s.ring.as_mut()) {
                if ring.slots() >= ch {
                    if let Ok(chunk) = ring.read_chunk(ch) {
                        let (a, b) = chunk.as_slices();
                        let mut mono = 0.0;
                        for (o, s) in frame.iter_mut().zip(a.iter().chain(b.iter())) {
                            mono += *s;
                            *o = *s * self.gain * self.vol;
                        }
                        chunk.commit_all();
                        tap.push(mono / ch as f32 * self.gain);
                        played += 1;
                        got = true;
                    }
                } else {
                    self.underrun();
                }
            }
            if !got {
                frame.iter_mut().for_each(|s| *s = 0.0);
                tap.push(0.0);
                if !self.primed {
                    // Nothing audible; fades restart from silence.
                    self.gain = 0.0;
                }
            }
        }
        self.flush_played(&mut played);
    }

    fn flush_played(&mut self, played: &mut u64) {
        if *played > 0 {
            self.shared.played_frames.fetch_add(*played, Ordering::AcqRel);
            *played = 0;
        }
    }

    fn check_primed(&mut self) {
        if self.primed || self.ended {
            return;
        }
        let Some(seg) = self.current.as_ref() else { return };
        let Some(ring) = seg.ring.as_ref() else { return };
        let eof = seg.eof.load(Ordering::Acquire);
        if ring.slots() >= self.prime_samples || (eof && !ring.is_empty()) {
            self.primed = true;
            self.shared.primed.store(true, Ordering::Release);
        } else if eof && ring.is_empty() {
            self.finish();
        }
    }

    fn underrun(&mut self) {
        let eof = self.current.as_ref().is_some_and(|s| s.eof.load(Ordering::Acquire));
        self.primed = false;
        self.shared.primed.store(false, Ordering::Release);
        self.gain = 0.0;
        if eof {
            self.finish();
        }
    }

    fn finish(&mut self) {
        if !self.ended {
            self.ended = true;
            if let Some(seg) = &self.current {
                self.shared.drained_gen.store(seg.generation, Ordering::Release);
            }
        }
    }
}

/// Keeps the output alive; dropping it stops the device/clock thread.
pub struct OutputHandle {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    pub device_name: Option<String>,
}

impl Drop for OutputHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            t.thread().unpark();
            let _ = t.join();
        }
    }
}

/// Silent output that consumes audio in real time (tests, no device).
pub fn start_null(shared: Arc<OutputShared>) -> (OutputHandle, SharedPort) {
    let (mut r, port) = renderer(shared.clone());
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let thread = std::thread::Builder::new()
        .name("navo-null-out".into())
        .spawn(move || {
            let ch = shared.channels.max(1) as usize;
            let rate = u64::from(shared.rate.max(1));
            let mut buf = vec![0.0f32; 4096 * ch];
            let start = Instant::now();
            let mut rendered: u64 = 0;
            while !stop2.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(5));
                let due = start.elapsed().as_micros() as u64 * rate / 1_000_000;
                while rendered < due {
                    let frames = ((due - rendered) as usize).min(4096);
                    r.render(&mut buf[..frames * ch]);
                    rendered += frames as u64;
                }
            }
        })
        .ok();
    (OutputHandle { stop, thread, device_name: None }, port)
}

/// Result of opening the device: shared state, segment port, device name.
type Ready = Result<(Arc<OutputShared>, SharedPort, Option<String>), String>;

/// Open the default cpal output device. The stream lives on its own thread
/// because `cpal::Stream` is not `Send` on every host.
pub fn start_cpal(volume: f32) -> Result<(Arc<OutputShared>, OutputHandle, SharedPort), String> {
    use std::sync::mpsc;
    let (ready_tx, ready_rx) = mpsc::channel::<Ready>();
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let thread = std::thread::Builder::new()
        .name("navo-cpal-out".into())
        .spawn(move || cpal_thread(volume, stop2, ready_tx))
        .map_err(|e| e.to_string())?;
    match ready_rx.recv_timeout(Duration::from_secs(10)) {
        Ok(Ok((shared, port, name))) => {
            Ok((shared, OutputHandle { stop, thread: Some(thread), device_name: name }, port))
        }
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(_) => {
            stop.store(true, Ordering::Release);
            Err("output device did not open in time".into())
        }
    }
}

/// The default output device with its default config and display name.
fn open_default() -> Result<(cpal::Device, Option<String>, cpal::StreamConfig, cpal::SampleFormat), String> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    tracing::info!(host = ?host.id(), "opening audio output");
    let Some(device) = host.default_output_device() else {
        return Err("no default output device".into());
    };
    let name = device.description().ok().map(|d| d.name().to_string());
    let config = device.default_output_config().map_err(|e| format!("default output config: {e}"))?;
    let format = config.sample_format();
    let stream_config: cpal::StreamConfig = config.into();
    tracing::info!(
        device = name.as_deref().unwrap_or("?"),
        rate = stream_config.sample_rate,
        channels = stream_config.channels,
        ?format,
        "audio output config"
    );
    Ok((device, name, stream_config, format))
}

#[cfg(target_os = "macos")]
fn cpal_thread(volume: f32, stop: Arc<AtomicBool>, ready: std::sync::mpsc::Sender<Ready>) {
    macos::cpal_thread(volume, stop, ready);
}

#[cfg(not(target_os = "macos"))]
fn cpal_thread(volume: f32, stop: Arc<AtomicBool>, ready: std::sync::mpsc::Sender<Ready>) {
    use cpal::traits::{DeviceTrait, StreamTrait};
    let (device, name, stream_config, format) = match open_default() {
        Ok(d) => d,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    let shared = OutputShared::new(stream_config.sample_rate, stream_config.channels, volume);
    let (renderer, port) = renderer(shared.clone());
    let err_fn = |e: cpal::Error| tracing::error!("audio output stream error: {e}");

    let stream = match format {
        cpal::SampleFormat::F32 => {
            let mut r = renderer;
            device.build_output_stream(
                stream_config,
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| r.render(data),
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::I16 => build_converting::<i16>(&device, stream_config, renderer, err_fn),
        cpal::SampleFormat::I32 => build_converting::<i32>(&device, stream_config, renderer, err_fn),
        cpal::SampleFormat::U16 => build_converting::<u16>(&device, stream_config, renderer, err_fn),
        cpal::SampleFormat::F64 => build_converting::<f64>(&device, stream_config, renderer, err_fn),
        other => {
            let _ = ready.send(Err(format!("unsupported sample format {other}")));
            return;
        }
    };
    let stream = match stream {
        Ok(s) => s,
        Err(e) => {
            let _ = ready.send(Err(format!("build output stream: {e}")));
            return;
        }
    };
    if let Err(e) = stream.play() {
        let _ = ready.send(Err(format!("start output stream: {e}")));
        return;
    }
    if ready.send(Ok((shared, port, name))).is_err() {
        return;
    }
    while !stop.load(Ordering::Acquire) {
        std::thread::park_timeout(Duration::from_millis(200));
    }
    drop(stream);
    tracing::debug!("audio output closed");
}

#[cfg(not(target_os = "macos"))]
fn build_converting<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut r: Renderer,
    err_fn: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<cpal::Stream, cpal::Error>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    use cpal::traits::DeviceTrait;
    let mut scratch = vec![0.0f32; 16384];
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            if scratch.len() < data.len() {
                scratch.resize(data.len(), 0.0);
            }
            let buf = &mut scratch[..data.len()];
            r.render(buf);
            for (o, s) in data.iter_mut().zip(buf.iter()) {
                *o = T::from_sample(*s);
            }
        },
        err_fn,
        None,
    )
}

/// macOS: the stream follows the system's default output device (AirPods
/// connecting, a display with speakers plugged in). CoreAudio binds a stream
/// to one device, so a listener on `kAudioHardwarePropertyDefaultOutputDevice`
/// (and the stream's own error callback, for a device that disappears) asks
/// this thread to reopen. The renderer is shared between the successive
/// streams behind a mutex that is only ever contended during the swap.
///
/// Limit: the decoder's resampler and the position clock are built for the
/// rate and channel count of the first device, so a new default device is
/// followed only when it uses the same ones (48 kHz stereo is the common
/// case on Apple Silicon: speakers, AirPods, most displays). Otherwise the
/// old stream is kept and the log says why.
#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    use cpal::traits::{DeviceTrait, StreamTrait};
    use std::ffi::c_void;

    #[repr(C)]
    struct AudioObjectPropertyAddress {
        selector: u32,
        scope: u32,
        element: u32,
    }

    type Listener = unsafe extern "C" fn(u32, u32, *const AudioObjectPropertyAddress, *mut c_void) -> i32;

    #[link(name = "CoreAudio", kind = "framework")]
    unsafe extern "C" {
        fn AudioObjectAddPropertyListener(
            id: u32,
            addr: *const AudioObjectPropertyAddress,
            listener: Listener,
            data: *mut c_void,
        ) -> i32;
        fn AudioObjectRemovePropertyListener(
            id: u32,
            addr: *const AudioObjectPropertyAddress,
            listener: Listener,
            data: *mut c_void,
        ) -> i32;
    }

    const fn fourcc(s: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*s)
    }
    const SYSTEM_OBJECT: u32 = 1;
    const DEFAULT_OUTPUT: AudioObjectPropertyAddress =
        AudioObjectPropertyAddress { selector: fourcc(b"dOut"), scope: fourcc(b"glob"), element: 0 };

    unsafe extern "C" fn on_change(
        _id: u32,
        _n: u32,
        _addr: *const AudioObjectPropertyAddress,
        data: *mut c_void,
    ) -> i32 {
        // SAFETY: `data` is the `Arc<AtomicBool>` leaked by `Watcher::new`,
        // alive until `Watcher::drop` removed this listener.
        unsafe { (*(data as *const AtomicBool)).store(true, Ordering::Release) };
        0
    }

    /// Sets `flag` whenever the default output device changes.
    struct Watcher {
        flag: Arc<AtomicBool>,
        registered: bool,
    }

    impl Watcher {
        fn new(flag: Arc<AtomicBool>) -> Self {
            let data = Arc::into_raw(flag.clone()) as *mut c_void;
            // SAFETY: valid static address, a listener with the documented
            // signature and a pointer we own until `drop`.
            let status =
                unsafe { AudioObjectAddPropertyListener(SYSTEM_OBJECT, &DEFAULT_OUTPUT, on_change, data) };
            if status != 0 {
                tracing::debug!(status, "cannot watch the default output device");
                // SAFETY: the listener was not registered; take the Arc back.
                unsafe { drop(Arc::from_raw(data as *const AtomicBool)) };
            }
            Self { flag, registered: status == 0 }
        }
    }

    impl Drop for Watcher {
        fn drop(&mut self) {
            if self.registered {
                let data = Arc::as_ptr(&self.flag) as *mut c_void;
                // SAFETY: same arguments as the registration.
                unsafe {
                    AudioObjectRemovePropertyListener(SYSTEM_OBJECT, &DEFAULT_OUTPUT, on_change, data);
                    drop(Arc::from_raw(data as *const AtomicBool));
                }
            }
        }
    }

    type SharedRenderer = Arc<Mutex<Renderer>>;

    fn build_stream(
        device: &cpal::Device,
        config: cpal::StreamConfig,
        format: cpal::SampleFormat,
        r: SharedRenderer,
        lost: Arc<AtomicBool>,
    ) -> Result<cpal::Stream, String> {
        let err_fn = move |e: cpal::Error| {
            tracing::error!("audio output stream error: {e}");
            lost.store(true, Ordering::Release);
        };
        let res = match format {
            cpal::SampleFormat::F32 => device.build_output_stream(
                config,
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| render_locked(&r, data),
                err_fn,
                None,
            ),
            cpal::SampleFormat::I16 => build_converting::<i16>(device, config, r, err_fn),
            cpal::SampleFormat::I32 => build_converting::<i32>(device, config, r, err_fn),
            cpal::SampleFormat::U16 => build_converting::<u16>(device, config, r, err_fn),
            cpal::SampleFormat::F64 => build_converting::<f64>(device, config, r, err_fn),
            other => return Err(format!("unsupported sample format {other}")),
        };
        res.map_err(|e| format!("build output stream: {e}"))
    }

    /// Render through the shared renderer; silence if the swap holds the lock.
    fn render_locked(r: &SharedRenderer, out: &mut [f32]) {
        match r.try_lock() {
            Ok(mut g) => g.render(out),
            Err(_) => out.iter_mut().for_each(|s| *s = 0.0),
        }
    }

    fn build_converting<T>(
        device: &cpal::Device,
        config: cpal::StreamConfig,
        r: SharedRenderer,
        err_fn: impl FnMut(cpal::Error) + Send + 'static,
    ) -> Result<cpal::Stream, cpal::Error>
    where
        T: cpal::SizedSample + cpal::FromSample<f32>,
    {
        let mut scratch: Vec<f32> = Vec::new();
        device.build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                scratch.resize(data.len(), 0.0);
                render_locked(&r, &mut scratch);
                for (o, s) in data.iter_mut().zip(scratch.iter()) {
                    *o = T::from_sample(*s);
                }
            },
            err_fn,
            None,
        )
    }

    pub fn cpal_thread(volume: f32, stop: Arc<AtomicBool>, ready: std::sync::mpsc::Sender<Ready>) {
        let (device, name, config, format) = match open_default() {
            Ok(d) => d,
            Err(e) => {
                let _ = ready.send(Err(e));
                return;
            }
        };
        let shared = OutputShared::new(config.sample_rate, config.channels, volume);
        let (renderer, port) = renderer(shared.clone());
        let renderer: SharedRenderer = Arc::new(Mutex::new(renderer));
        let changed = Arc::new(AtomicBool::new(false));
        let _watcher = Watcher::new(changed.clone());
        let mut stream =
            match build_stream(&device, config, format, renderer.clone(), changed.clone()) {
                Ok(s) => Some(s),
                Err(e) => {
                    let _ = ready.send(Err(e));
                    return;
                }
            };
        if let Err(e) = stream.as_ref().map(|s| s.play()).unwrap_or(Ok(())) {
            let _ = ready.send(Err(format!("start output stream: {e}")));
            return;
        }
        if ready.send(Ok((shared.clone(), port, name.clone()))).is_err() {
            return;
        }
        let mut current_name = name;
        while !stop.load(Ordering::Acquire) {
            std::thread::park_timeout(Duration::from_millis(200));
            if !changed.swap(false, Ordering::AcqRel) {
                continue;
            }
            // CoreAudio may still be settling: give the new default a moment
            std::thread::sleep(Duration::from_millis(300));
            match open_default() {
                Ok((dev, new_name, cfg, fmt)) => {
                    if new_name == current_name && stream.is_some() {
                        continue;
                    }
                    if cfg.sample_rate != shared.rate || cfg.channels != shared.channels {
                        tracing::warn!(
                            device = new_name.as_deref().unwrap_or("?"),
                            rate = cfg.sample_rate,
                            channels = cfg.channels,
                            "new default output device uses another format; keeping the current stream"
                        );
                        continue;
                    }
                    drop(stream.take());
                    match build_stream(&dev, cfg, fmt, renderer.clone(), changed.clone()) {
                        Ok(s) => match s.play() {
                            Ok(()) => {
                                tracing::info!(
                                    device = new_name.as_deref().unwrap_or("?"),
                                    "audio output switched"
                                );
                                current_name = new_name;
                                stream = Some(s);
                            }
                            Err(e) => tracing::warn!("cannot start the new output stream: {e}"),
                        },
                        Err(e) => tracing::warn!("cannot open the new default output device: {e}"),
                    }
                }
                Err(e) => tracing::warn!("default output device changed but cannot be opened: {e}"),
            }
        }
        drop(stream);
        tracing::debug!("audio output closed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(shared: &OutputShared, generation: u64, frames: usize, eof: bool) -> Segment {
        let (mut p, c) = segment_ring(shared);
        let ch = shared.channels as usize;
        for i in 0..frames * ch {
            let _ = p.push(if i % 2 == 0 { 0.5 } else { -0.5 });
        }
        Segment { generation, base: Duration::ZERO, ring: Some(c), eof: Arc::new(AtomicBool::new(eof)) }
    }

    #[test]
    fn plays_counts_and_drains() {
        let shared = OutputShared::new(1000, 2, 1.0);
        let (mut r, port) = renderer(shared.clone());
        shared.playing.store(true, Ordering::Relaxed);
        port.lock().unwrap_or_else(|e| e.into_inner()).send(seg(&shared, 1, 300, true));
        let mut out = vec![0.0; 2 * 100];
        for _ in 0..4 {
            r.render(&mut out);
        }
        assert_eq!(shared.current_gen.load(Ordering::Relaxed), 1);
        assert_eq!(shared.position().1, Duration::from_millis(300));
        assert_eq!(shared.drained_gen.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn waits_for_prime_and_respects_pause() {
        let shared = OutputShared::new(1000, 1, 1.0);
        let (mut r, port) = renderer(shared.clone());
        shared.playing.store(true, Ordering::Relaxed);
        // 100 frames < 0.4 s prime threshold and not eof: nothing plays.
        port.lock().unwrap_or_else(|e| e.into_inner()).send(seg(&shared, 1, 100, false));
        let mut out = vec![1.0; 50];
        r.render(&mut out);
        assert!(out.iter().all(|&s| s == 0.0));
        assert_eq!(shared.position().1, Duration::ZERO);
        assert!(!shared.primed.load(Ordering::Relaxed));

        port.lock().unwrap_or_else(|e| e.into_inner()).send(seg(&shared, 2, 600, false));
        shared.playing.store(false, Ordering::Relaxed);
        r.render(&mut out);
        assert_eq!(shared.current_gen.load(Ordering::Relaxed), 2);
        assert!(shared.primed.load(Ordering::Relaxed));
        assert_eq!(shared.position().1, Duration::ZERO, "paused must not consume");
        shared.playing.store(true, Ordering::Relaxed);
        r.render(&mut out);
        assert_eq!(shared.position().1, Duration::from_millis(50));
        // Fade-in: starts quiet.
        assert!(out[0].abs() < 0.2);
    }

    #[test]
    fn stale_segments_are_rejected() {
        let shared = OutputShared::new(1000, 1, 1.0);
        let (_r, port) = renderer(shared.clone());
        let mut p = port.lock().unwrap_or_else(|e| e.into_inner());
        p.set_min_gen(5);
        assert!(!p.send(seg(&shared, 4, 1, true)));
        assert!(p.send(seg(&shared, 5, 1, true)));
    }

    #[test]
    fn curve_is_monotonic() {
        assert_eq!(volume_curve(0.0), 0.0);
        assert_eq!(volume_curve(1.0), 1.0);
        assert_eq!(volume_curve(2.0), 1.0);
        assert!(volume_curve(0.5) < 0.5);
    }
}
