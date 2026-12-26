//! Decoder thread: symphonia → f32 → resample (rubato) → channel map → ring.
//!
//! One thread per loaded stream. Reads may block on the network here; the
//! audio callback never waits for this thread.

use crate::output::{OutputShared, Segment, SharedPort, segment_ring};
use audioadapter_buffers::direct::InterleavedSlice;
use navo_core::{MediaReader, StreamInfo, StreamSource};
use navo_core::{tr, trf};
use rtrb::Producer;
use rubato::{Fft, FixedSync, Resampler};
use std::io::{Read, Seek, SeekFrom};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::time::Duration;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase, Timestamp};

/// Give up after this many undecodable packets in a row.
const MAX_CONSECUTIVE_ERRORS: u32 = 50;
/// Resampler input chunk (frames).
const RESAMPLE_CHUNK: usize = 1024;

pub enum DecodeCmd {
    Seek { position: Duration, generation: u64 },
}

/// Messages from the decoder thread to the engine. `track` is the generation
/// of the `load` that started the decoder.
#[derive(Debug)]
pub enum DecodeEvent {
    Opened {
        track: u64,
        duration: Option<Duration>,
        info: StreamInfo,
    },
    /// Seek finished; `position` is where playback continues.
    Seeked {
        track: u64,
        generation: u64,
        position: Duration,
    },
    Failed {
        track: u64,
        message: String,
    },
}

pub struct DecodeCtx {
    pub source: StreamSource,
    pub generation: u64,
    pub start: Duration,
    pub shared: Arc<OutputShared>,
    pub port: SharedPort,
    pub cmds: Receiver<DecodeCmd>,
    pub events: Sender<DecodeEvent>,
    /// Download progress, readable from the engine (f32 bits).
    pub buffered: Arc<std::sync::atomic::AtomicU32>,
}

/// Adapts navo's [`MediaReader`] to symphonia's `MediaSource`, and keeps the
/// download progress visible to the engine.
struct Source {
    inner: Box<dyn MediaReader>,
    buffered: Arc<std::sync::atomic::AtomicU32>,
}

impl Source {
    fn publish(&self) {
        // Readers that can't tell their progress count as fully buffered.
        let f = self.inner.buffered_fraction().unwrap_or(1.0);
        self.buffered.store(f.to_bits(), Ordering::Relaxed);
    }
}

impl Read for Source {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf);
        self.publish();
        n
    }
}

impl Seek for Source {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(pos)
    }
}

impl MediaSource for Source {
    fn is_seekable(&self) -> bool {
        self.inner.is_seekable()
    }
    fn byte_len(&self) -> Option<u64> {
        self.inner.byte_len()
    }
}

pub fn spawn(ctx: DecodeCtx) {
    let events = ctx.events.clone();
    let track = ctx.generation;
    let res = std::thread::Builder::new().name("navo-decode".into()).spawn(move || run(ctx));
    if let Err(e) = res {
        let _ = events.send(DecodeEvent::Failed { track, message: e.to_string() });
    }
}

struct Opened {
    /// `None` only transiently while re-probing.
    format: Option<Box<dyn FormatReader>>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    duration: Option<Duration>,
    info: StreamInfo,
    hint: Option<String>,
}

fn open(source: StreamSource, buffered: Arc<std::sync::atomic::AtomicU32>) -> Result<Opened, String> {
    let StreamSource { reader, format_hint, info } = source;
    let src = Source { inner: reader, buffered };
    src.publish();
    let mss = MediaSourceStream::new(Box::new(src), MediaSourceStreamOptions::default());
    probe(mss, format_hint, info)
}

fn probe(
    mss: MediaSourceStream<'static>,
    hint_ext: Option<String>,
    mut info: StreamInfo,
) -> Result<Opened, String> {
    let mut hint = Hint::new();
    if let Some(ext) = hint_ext.as_deref() {
        hint.with_extension(ext);
    }
    let format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| {
            trf!(
                "не удалось распознать формат: {e}",
                "unknown audio format: {e}",
                "audio formatini aniqlab bölmadi: {e}"
            )
        })?;
    let track = format.default_track(TrackType::Audio).ok_or(tr!(
        "нет аудиодорожки",
        "no audio track",
        "audio yöl yöq"
    ))?;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or(tr!("нет параметров кодека", "no codec parameters", "kodek parametrlari yöq"))?
        .clone();
    let decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|e| {
            trf!(
                "кодек не поддерживается: {e}",
                "codec not supported: {e}",
                "kodek qöllab-quvvatlanmaydi: {e}"
            )
        })?;

    let time_base = track.time_base;
    let duration = track
        .duration
        .zip(time_base)
        .and_then(|(d, tb)| tb.calc_duration(d))
        .map(time_to_duration)
        .or_else(|| {
            let frames = track.num_frames?;
            let rate = params.sample_rate.filter(|r| *r > 0)?;
            Some(Duration::from_secs_f64(frames as f64 / f64::from(rate)))
        })
        .filter(|d| !d.is_zero());

    if info.sample_rate.is_none() {
        info.sample_rate = params.sample_rate;
    }
    if info.codec.is_empty() {
        info.codec = codec_name(params.codec);
    }
    tracing::debug!(codec = ?params.codec, rate = ?params.sample_rate, ?duration, "stream opened");
    let track_id = track.id;
    Ok(Opened { track_id, format: Some(format), decoder, time_base, duration, info, hint: hint_ext })
}

fn codec_name(id: symphonia::core::codecs::audio::AudioCodecId) -> String {
    use symphonia::core::codecs::audio::well_known::*;
    let name = match id {
        CODEC_ID_MP3 => "MP3",
        CODEC_ID_AAC => "AAC",
        CODEC_ID_FLAC => "FLAC",
        CODEC_ID_VORBIS => "Vorbis",
        CODEC_ID_ALAC => "ALAC",
        CODEC_ID_OPUS => "Opus",
        _ => "PCM",
    };
    name.to_string()
}

fn time_to_duration(t: Time) -> Duration {
    Duration::from_secs_f64(t.as_secs_f64().max(0.0))
}

fn run(ctx: DecodeCtx) {
    let DecodeCtx { source, generation, start, shared, port, cmds, events, buffered } = ctx;
    let opened = match open(source, buffered) {
        Ok(o) => o,
        Err(message) => {
            tracing::warn!("open failed: {message}");
            let _ = events.send(DecodeEvent::Failed { track: generation, message });
            return;
        }
    };
    let _ = events.send(DecodeEvent::Opened {
        track: generation,
        duration: opened.duration,
        info: opened.info.clone(),
    });
    let mut d = Decoder::new(opened, shared, port, events, generation);
    if start.is_zero() {
        d.start_segment(generation, Duration::ZERO);
    } else {
        d.seek(start, generation);
    }
    d.run(cmds);
}

struct Decoder {
    o: Opened,
    shared: Arc<OutputShared>,
    port: SharedPort,
    events: Sender<DecodeEvent>,
    track: u64,
    generation: u64,
    ring: Option<Producer<f32>>,
    eof_flag: Arc<AtomicBool>,
    eof: bool,
    /// Device-format samples waiting for ring space.
    pending: Vec<f32>,
    pending_pos: usize,
    /// Source-format interleaved samples waiting for the resampler.
    rs_in: Vec<f32>,
    rs_out: Vec<f32>,
    rs_scratch: Vec<f32>,
    resampler: Option<Box<dyn Resampler<f32>>>,
    /// (rate, channels) of the decoded audio the resampler was built for.
    src_spec: Option<(u32, usize)>,
    rs_skip: usize,
    rs_total_in: u64,
    rs_total_out: u64,
    decode_buf: Vec<f32>,
    /// Discard source frames before this timestamp (after an accurate seek).
    skip_until: Option<Timestamp>,
    errors: u32,
    /// The format reader returned end-of-stream.
    hit_eof: bool,
}

impl Decoder {
    fn new(
        o: Opened,
        shared: Arc<OutputShared>,
        port: SharedPort,
        events: Sender<DecodeEvent>,
        track: u64,
    ) -> Self {
        Self {
            o,
            shared,
            port,
            events,
            track,
            generation: 0,
            ring: None,
            eof_flag: Arc::new(AtomicBool::new(false)),
            eof: false,
            pending: Vec::new(),
            pending_pos: 0,
            rs_in: Vec::new(),
            rs_out: Vec::new(),
            rs_scratch: Vec::new(),
            resampler: None,
            src_spec: None,
            rs_skip: 0,
            rs_total_in: 0,
            rs_total_out: 0,
            decode_buf: Vec::new(),
            skip_until: None,
            errors: 0,
            hit_eof: false,
        }
    }

    fn start_segment(&mut self, generation: u64, base: Duration) {
        let (tx, rx) = segment_ring(&self.shared);
        self.eof_flag = Arc::new(AtomicBool::new(false));
        self.eof = false;
        self.ring = Some(tx);
        self.generation = generation;
        self.pending.clear();
        self.pending_pos = 0;
        self.reset_resampler();
        let seg = Segment { generation, base, ring: Some(rx), eof: self.eof_flag.clone() };
        let mut port = self.port.lock().unwrap_or_else(|e| e.into_inner());
        port.send(seg);
    }

    fn reset_resampler(&mut self) {
        self.rs_in.clear();
        if let Some(r) = self.resampler.as_mut() {
            r.reset();
            self.rs_skip = r.output_delay();
        }
        self.rs_total_in = 0;
        self.rs_total_out = 0;
    }

    /// Some readers (FLAC, MP4) can't seek once they returned end-of-stream:
    /// rewind the byte stream and probe again.
    fn reopen(&mut self) -> Result<(), String> {
        let format = self.o.format.take().ok_or(tr!("поток закрыт", "stream closed", "oqim yopilgan"))?;
        let mut mss = format.into_inner();
        mss.seek(SeekFrom::Start(0))
            .map_err(|e| trf!("ошибка чтения: {e}", "read error: {e}", "öqiş xatosi: {e}"))?;
        let info = self.o.info.clone();
        self.o = probe(mss, self.o.hint.clone(), info)?;
        self.src_spec = None;
        self.resampler = None;
        Ok(())
    }

    fn seek(&mut self, position: Duration, generation: u64) {
        if self.hit_eof {
            self.hit_eof = false;
            if let Err(e) = self.reopen() {
                tracing::warn!("cannot reopen stream for seeking: {e}");
                let _ = self.events.send(DecodeEvent::Failed { track: self.track, message: e });
                self.start_segment(generation, position);
                self.mark_eof();
                return;
            }
        }
        let Some(format) = self.o.format.as_mut() else { return };
        let time = Time::try_from_secs_f64(position.as_secs_f64()).unwrap_or(Time::from(0u8));
        let track_id = Some(self.o.track_id);
        let res = match format.seek(SeekMode::Accurate, SeekTo::Time { time, track_id }) {
            Ok(r) => Ok(r),
            Err(e) => {
                tracing::debug!("accurate seek failed ({e}), trying coarse");
                format.seek(SeekMode::Coarse, SeekTo::Time { time, track_id })
            }
        };
        self.o.decoder.reset();
        let reached = match res {
            Ok(seeked) => {
                self.skip_until = (seeked.required_ts > seeked.actual_ts).then_some(seeked.required_ts);
                position
            }
            Err(e) => {
                tracing::warn!("seek to {position:?} failed: {e}");
                // Restart from the beginning if possible so the reported
                // position matches what is heard.
                self.skip_until = None;
                let zero = SeekTo::Time { time: Time::from(0u8), track_id: Some(self.o.track_id) };
                if format.seek(SeekMode::Coarse, zero).is_ok() {
                    self.o.decoder.reset();
                    Duration::ZERO
                } else {
                    position
                }
            }
        };
        self.start_segment(generation, reached);
        let _ = self.events.send(DecodeEvent::Seeked { track: self.track, generation, position: reached });
    }

    fn handle(&mut self, cmd: DecodeCmd, cmds: &Receiver<DecodeCmd>) {
        // Coalesce queued seeks: only the newest matters.
        let mut last = cmd;
        while let Ok(next) = cmds.try_recv() {
            last = next;
        }
        match last {
            DecodeCmd::Seek { position, generation } => self.seek(position, generation),
        }
    }

    fn run(&mut self, cmds: Receiver<DecodeCmd>) {
        loop {
            match cmds.try_recv() {
                Ok(cmd) => {
                    self.handle(cmd, &cmds);
                    continue;
                }
                Err(TryRecvError::Disconnected) => return,
                Err(TryRecvError::Empty) => {}
            }
            if !self.flush_pending() {
                // Ring full: wait for space or a command.
                match cmds.recv_timeout(Duration::from_millis(15)) {
                    Ok(cmd) => self.handle(cmd, &cmds),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                continue;
            }
            if self.eof {
                // Everything is in the ring now; let the renderer drain it.
                self.eof_flag.store(true, Ordering::Release);
                match cmds.recv() {
                    Ok(cmd) => self.handle(cmd, &cmds),
                    Err(_) => return,
                }
                continue;
            }
            if let Err(message) = self.decode_next() {
                tracing::warn!("decoding stopped: {message}");
                let _ = self.events.send(DecodeEvent::Failed { track: self.track, message });
                // Let what is buffered play out, then the track ends.
                self.mark_eof();
            }
        }
    }

    /// Push pending samples into the ring. Returns true when all were written.
    fn flush_pending(&mut self) -> bool {
        let Some(ring) = self.ring.as_mut() else {
            self.pending.clear();
            self.pending_pos = 0;
            return true;
        };
        let left = self.pending.len() - self.pending_pos;
        if left == 0 {
            return true;
        }
        if ring.is_abandoned() {
            // Renderer moved on (newer segment); drop the data.
            self.pending.clear();
            self.pending_pos = 0;
            return true;
        }
        let n = left.min(ring.slots());
        if n > 0
            && let Ok(chunk) = ring.write_chunk_uninit(n)
        {
            let src = &self.pending[self.pending_pos..self.pending_pos + n];
            chunk.fill_from_iter(src.iter().copied());
            self.pending_pos += n;
        }
        if self.pending_pos == self.pending.len() {
            self.pending.clear();
            self.pending_pos = 0;
            true
        } else {
            false
        }
    }

    /// The stream is finished: flush the resampler tail. The eof flag is
    /// raised by the main loop once every pending sample is in the ring.
    fn mark_eof(&mut self) {
        self.flush_resampler();
        self.eof = true;
    }

    fn decode_next(&mut self) -> Result<(), String> {
        let Some(format) = self.o.format.as_mut() else {
            self.mark_eof();
            return Ok(());
        };
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => {
                self.hit_eof = true;
                self.mark_eof();
                return Ok(());
            }
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                self.hit_eof = true;
                self.mark_eof();
                return Ok(());
            }
            Err(SymError::IoError(e)) => {
                return Err(trf!("ошибка чтения: {e}", "read error: {e}", "öqiş xatosi: {e}"));
            }
            Err(SymError::ResetRequired) => {
                return self.rebuild_decoder();
            }
            Err(SymError::DecodeError(e)) => return self.bad_packet(e),
            Err(e) => return Err(e.to_string()),
        };
        if packet.track_id != self.o.track_id {
            return Ok(());
        }
        let pts = packet.pts;
        let buf = match self.o.decoder.decode(&packet) {
            Ok(b) => b,
            Err(SymError::DecodeError(e)) => return self.bad_packet(e),
            Err(SymError::IoError(e)) => return self.bad_packet_owned(e.to_string()),
            Err(SymError::ResetRequired) => return self.rebuild_decoder(),
            Err(e) => return Err(e.to_string()),
        };
        self.errors = 0;
        let rate = buf.spec().rate();
        let channels = buf.spec().channels().count().max(1);
        let frames = buf.frames();
        if frames == 0 || rate == 0 {
            return Ok(());
        }
        self.decode_buf.resize(frames * channels, 0.0);
        buf.copy_to_slice_interleaved(&mut self.decode_buf[..]);

        let mut skip_frames = 0usize;
        if let Some(until) = self.skip_until {
            let diff = until.get().saturating_sub(pts.get()).max(0);
            let skip = match self.o.time_base {
                Some(tb) => {
                    let secs = diff as f64 * f64::from(tb.numer.get()) / f64::from(tb.denom.get());
                    (secs * f64::from(rate)).round() as usize
                }
                None => diff as usize,
            };
            if skip >= frames {
                return Ok(());
            }
            skip_frames = skip;
            self.skip_until = None;
        }
        let samples = std::mem::take(&mut self.decode_buf);
        self.push_source(&samples[skip_frames * channels..], rate, channels);
        self.decode_buf = samples;
        Ok(())
    }

    fn bad_packet(&mut self, e: &str) -> Result<(), String> {
        self.bad_packet_owned(e.to_string())
    }

    fn bad_packet_owned(&mut self, e: String) -> Result<(), String> {
        self.errors += 1;
        tracing::debug!("skipping bad packet: {e}");
        if self.errors >= MAX_CONSECUTIVE_ERRORS {
            Err(trf!("поток повреждён: {e}", "stream damaged: {e}", "oqim buzilgan: {e}"))
        } else {
            Ok(())
        }
    }

    fn rebuild_decoder(&mut self) -> Result<(), String> {
        let format = self.o.format.as_ref().ok_or(tr!("поток закрыт", "stream closed", "oqim yopilgan"))?;
        let track = format.default_track(TrackType::Audio).ok_or(tr!(
            "нет аудиодорожки",
            "no audio track",
            "audio yöl yöq"
        ))?;
        let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or(tr!(
            "нет параметров кодека",
            "no codec parameters",
            "kodek parametrlari yöq"
        ))?;
        self.o.track_id = track.id;
        self.o.time_base = track.time_base;
        self.o.decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Feed interleaved source samples through resampler + channel map into `pending`.
    fn push_source(&mut self, samples: &[f32], rate: u32, channels: usize) {
        if self.src_spec != Some((rate, channels)) {
            self.flush_resampler();
            self.src_spec = Some((rate, channels));
            self.resampler = None;
            if rate != self.shared.rate {
                match Fft::<f32>::new(
                    rate as usize,
                    self.shared.rate as usize,
                    RESAMPLE_CHUNK,
                    channels,
                    FixedSync::Input,
                ) {
                    Ok(r) => {
                        tracing::debug!(from = rate, to = self.shared.rate, "resampling");
                        self.resampler = Some(Box::new(r));
                    }
                    Err(e) => tracing::warn!("cannot build resampler: {e}; playing at wrong speed"),
                }
            }
            self.reset_resampler();
        }
        if self.resampler.is_none() {
            map_channels(samples, channels, self.shared.channels as usize, &mut self.pending);
            return;
        }
        self.rs_in.extend_from_slice(samples);
        while self.rs_in.len() >= RESAMPLE_CHUNK * channels {
            self.resample_chunk(RESAMPLE_CHUNK, channels);
        }
    }

    /// Run one resampler chunk from the front of `rs_in`: `frames` real
    /// frames, zero-padded up to the resampler's chunk size.
    fn resample_chunk(&mut self, frames: usize, channels: usize) {
        let Some(r) = self.resampler.as_mut() else { return };
        let in_frames = r.input_frames_next();
        let out_max = r.output_frames_max();
        let frames = frames.min(in_frames).min(self.rs_in.len() / channels);
        self.rs_scratch.clear();
        self.rs_scratch.extend_from_slice(&self.rs_in[..frames * channels]);
        self.rs_scratch.resize(in_frames * channels, 0.0);
        self.rs_in.drain(..frames * channels);
        self.rs_out.resize(out_max * channels, 0.0);
        let res = match (
            InterleavedSlice::new(&self.rs_scratch[..], channels, in_frames),
            InterleavedSlice::new_mut(&mut self.rs_out[..], channels, out_max),
        ) {
            (Ok(input), Ok(mut output)) => {
                r.process_into_buffer(&input, &mut output, None).map_err(|e| e.to_string())
            }
            (Err(e), _) | (_, Err(e)) => Err(e.to_string()),
        };
        let produced = match res {
            Ok((_, produced)) => produced.min(out_max),
            Err(e) => {
                tracing::warn!("resampler failed: {e}");
                return;
            }
        };
        self.rs_total_in += frames as u64;
        let skip = self.rs_skip.min(produced);
        self.rs_skip -= skip;
        self.rs_total_out += (produced - skip) as u64;
        map_channels(
            &self.rs_out[skip * channels..produced * channels],
            channels,
            self.shared.channels as usize,
            &mut self.pending,
        );
    }

    /// Push the resampler tail out (end of stream or format change).
    fn flush_resampler(&mut self) {
        let Some((rate, channels)) = self.src_spec else { return };
        if self.resampler.is_none() {
            return;
        }
        let left = self.rs_in.len() / channels;
        if left > 0 {
            self.resample_chunk(left, channels);
        }
        let ratio = f64::from(self.shared.rate) / f64::from(rate);
        let expected = (self.rs_total_in as f64 * ratio).round() as u64;
        for _ in 0..16 {
            if self.rs_total_out >= expected {
                break;
            }
            self.resample_chunk(0, channels);
        }
        // Trim overshoot.
        let over = self.rs_total_out.saturating_sub(expected) as usize * self.shared.channels as usize;
        let keep = self.pending.len().saturating_sub(over).max(self.pending_pos);
        self.pending.truncate(keep);
        self.rs_total_out = expected;
    }
}

/// Convert interleaved `src_ch` audio to `dst_ch`, appending to `out`.
pub fn map_channels(input: &[f32], src_ch: usize, dst_ch: usize, out: &mut Vec<f32>) {
    let src_ch = src_ch.max(1);
    let dst_ch = dst_ch.max(1);
    if src_ch == dst_ch {
        out.extend_from_slice(input);
        return;
    }
    out.reserve(input.len() / src_ch * dst_ch);
    for f in input.chunks_exact(src_ch) {
        match (src_ch, dst_ch) {
            (1, _) => {
                // Mono: same signal on the front pair, silence elsewhere.
                for c in 0..dst_ch {
                    out.push(if c < 2 { f[0] } else { 0.0 });
                }
            }
            (_, 1) => out.push((f[0] + f[1]) * 0.5),
            (2, _) => {
                out.extend_from_slice(f);
                out.extend(std::iter::repeat_n(0.0, dst_ch - 2));
            }
            (_, 2) => {
                // Standard order: FL FR FC LFE BL BR (SL SR).
                const K: f32 = std::f32::consts::FRAC_1_SQRT_2;
                let c = f.get(2).copied().unwrap_or(0.0);
                let (mut l, mut r) = (f[0] + K * c, f[1] + K * c);
                let mut norm = 1.0 + K;
                let mut i = 4;
                while i + 1 < src_ch {
                    l += K * f[i];
                    r += K * f[i + 1];
                    i += 2;
                }
                if src_ch > 4 {
                    norm += K;
                }
                out.push(l / norm);
                out.push(r / norm);
            }
            _ => {
                for c in 0..dst_ch {
                    out.push(f.get(c).copied().unwrap_or(0.0));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_mapping() {
        let mut out = Vec::new();
        map_channels(&[0.5, -0.5], 1, 2, &mut out);
        assert_eq!(out, [0.5, 0.5, -0.5, -0.5]);
        out.clear();
        map_channels(&[1.0, 0.0, 0.0, 1.0], 2, 1, &mut out);
        assert_eq!(out, [0.5, 0.5]);
        out.clear();
        map_channels(&[1.0, 2.0], 2, 4, &mut out);
        assert_eq!(out, [1.0, 2.0, 0.0, 0.0]);
        out.clear();
        map_channels(&[1.0, 1.0, 1.0, 0.0, 1.0, 1.0], 6, 2, &mut out);
        assert_eq!(out.len(), 2);
        assert!(out[0] > 0.9 && out[0] <= 1.0 + 1e-6);
    }
}
