# navo-audio — notes

Playback engine implementing `navo_core::PlayerControl`.

```rust
let engine = Engine::new(rt.handle().clone(), EngineOptions { volume: 0.7, bands: 48 })?; // real device
let engine = Engine::new_null(rt.handle().clone(), EngineOptions::default());        // silent
engine.output_device_name();
```

## Design

```
MediaReader ─► decoder thread ─────────────► rtrb ring (per segment) ─► renderer ─► cpal / null clock
              symphonia → f32 → rubato →                                 fade, volume ramp,
              channel map                                                position counter, PCM tap
```

* **Decoder thread** (`decode.rs`, one per loaded stream). It may block on the
  network. It probes with symphonia 0.6 (`format_hint` is the extension hint,
  `is_seekable`/`byte_len` come from the reader). It decodes, resamples to the
  device rate with rubato's `Fft` (FixedSync::Input, 1024-frame chunks; the
  output delay is trimmed and the tail flushed at EOF), maps channels
  (mono→front pair, 5.1/7.1→stereo downmix, otherwise copy/zero-fill) and
  pushes into the current segment's ring (2 s capacity). Seeks coalesce. A
  seek tries `SeekMode::Accurate` first and falls back to `Coarse`, then drops
  frames before `required_ts`. The FLAC and MP4 readers in symphonia 0.6 can't
  seek once they have returned end-of-stream. So a seek after EOF (replay,
  or seeking a finished track) recovers the stream with
  `FormatReader::into_inner()`, rewinds it and probes again.
* **Segments** (`output.rs`). Each load or seek gets a new *generation* and a
  fresh SPSC ring. The decoder hands the segment to the renderer through a
  small rtrb queue; the renderer returns old segments through another queue
  so they are freed off the audio thread. This flushes the ring without
  either side touching the other's end. Stale segments (from an older
  generation) are rejected via `SegmentPort::set_min_gen`.
* **Renderer** (real-time; no locks, no allocation). It waits until 0.4 s is
  buffered (or EOF) before starting a segment, and re-primes after an
  underrun, which shows as `Loading`. Pause/resume/seek/load use a 12 ms
  linear fade. Volume uses a perceptual cubic curve with ~30 ms smoothing.
  Position is `segment base + frames actually rendered / device rate`. It
  writes pre-volume mono PCM into a lock-free `SampleTap` for the visualizer.
  When a segment with EOF set runs empty, it publishes `drained_gen`.
* **Monitor thread** ("navo-player", 15 ms tick). It turns decoder events and
  renderer flags into `PlayerEvent`s: `StateChanged`, `TrackEnded` and
  `Error`.
* **Output**. `start_cpal` opens the default device on its own thread
  (`cpal::Stream` isn't `Send` on every host), using the device's default
  config (f32/i16/i32/u16/f64). If that fails, `Engine::new` logs a warning and
  falls back to the null output: a thread that renders in real time and
  discards the audio.
* **External sources** (Spotify). Commands go to `ExternalPlayback` through
  `tokio::runtime::Handle::spawn`; failures become `PlayerEvent::Error`.
  `ExternalEvent`s update an anchor `(position, Instant)`, and the position is
  interpolated while playing. Local commands update the state optimistically,
  and events override it. `Ended` → `TrackEnded`.
* **Spectrum** (`spectrum.rs`). It takes the last 2048 samples from the tap,
  applies a Hann window and a realfft, and folds bins into log-spaced bands
  from 40 Hz to 16 kHz (max bin per band; bands narrower than a bin are
  interpolated). It applies a +3 dB/octave tilt around 1 kHz, maps
  −66..−6 dBFS → 0..1, and smooths with fast attack (0.75/frame) and
  exponential release (τ 0.22 s, time-based). For external sources on Windows,
  `loopback.rs` captures the process tree of `audio_pid()` with WASAPI
  process loopback (`wasapi` 0.28, Windows 10 build 20348+) into a separate
  tap. If it can't, the visualizer gets zeros.

## Behaviour details / decisions

* `load(.., autoplay=false)` leaves the engine `Paused` at 0 (decoding and
  buffering continue).
* After `TrackEnded` the state is `Stopped`, with the position at the end and
  the decoder still alive. `play()` restarts from 0, and `seek()` makes the
  track playable again (`Paused` at the target).
* `stop()` drops the source. The decoder thread exits and the reader is
  dropped, which tells the downloader to stop.
* Decode errors: bad packets are skipped. After 50 in a row (or on a read
  error) it emits `PlayerEvent::Error`, plays out what's buffered and then goes
  to `Stopped` **without** `TrackEnded`; the UI decides whether to skip. If
  opening fails (unknown format, etc.), you get `Error` and `Stopped` at once.
* `buffered` in the snapshot comes from `MediaReader::buffered_fraction()`;
  readers that can't report it count as 1.0.
* Duration: track `duration`/`time_base`, then `num_frames / rate`, then the
  hint. Codec name falls back to symphonia's codec id when the provider left
  `info.codec` empty.
* Gapless `preload(next)` (not implemented yet). The renderer already plays a
  queue of segments. The plan: let the renderer keep a "next" segment and
  switch on drain rather than on arrival, with the decoder for the next track
  started early and its segment flagged `queued`.

## Tests

```
cargo test -p navo-audio
```

* Unit tests: band edges and lookup, dB mapping, spectrum peak, renderer
  (priming, pause doesn't consume, drain, stale segments), channel mapping.
* `tests/engine.rs` (null output, fed through `navo_core::progressive` in
  2 KB chunks from another thread): mp3, m4a (AAC-LC), flac, wav and ogg
  (vorbis) decode, the position advances, `TrackEnded` fires, seek reports the
  new position immediately and the track ends early, pause freezes the clock,
  garbage input → `Error`, and the spectrum peaks in the 440 Hz band
  independent of volume.
* Fixtures in `tests/fixtures` are 1 s 440 Hz sines made with ffmpeg
  (`-f lavfi -i sine=frequency=440:...`), each under 33 KB.

## Known gaps / risks

* The real device path (cpal/WASAPI) is untested on hardware. Things to check
  on Windows: device name, the rate (usually 48 kHz f32), no clicks on
  pause/seek, and latency of position vs. sound (we count frames handed to
  WASAPI, so the position is ahead by the device buffer, ~10–20 ms).
* There's no device-change handling: if the default device disappears, the
  stream errors are logged but playback stalls. Fix: rebuild the output on
  `cpal::ErrorKind::DeviceNotAvailable`/`DeviceChanged`.
* The process loopback is untested. It needs build 20348+, otherwise it fails
  and the visualizer shows zeros (logged at warn). The capture is fixed at
  48 kHz stereo float (autoconvert).
* A seek that arrives while the decoder is blocked in a network read is
  handled once the read returns (up to the 30 s stall timeout of the
  progressive buffer).
* Symphonia 0.6 decoders don't trim encoder delay/padding for MP3/AAC here,
  so there's a few ms of extra silence at the track edges.

## Requests for navo-core

* `cargo clippy -p navo-audio -- -D warnings` currently fails inside
  navo-core (`Queue::next` triggers `clippy::should_implement_trait`).
  navo-audio itself is clean with `--no-deps`. Please rename the method or
  add `#[allow]`.
* Not blocking. Nice to have: a `PlayerControl::preload(source)` for gapless
  playback, and a way to get the device list / choose an output device.
