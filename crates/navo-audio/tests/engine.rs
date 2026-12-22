//! End-to-end tests on the silent output: progressive buffer → decoder →
//! renderer clock. Fixtures: 1 s 440 Hz sine (see `tests/fixtures`).

use navo_audio::spectrum::band_of;
use navo_audio::{Engine, EngineOptions};
use navo_core::{
    PlayState, PlaybackSource, PlayerControl, PlayerEvent, StreamInfo, StreamSource, progressive,
};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

fn fixture(name: &str) -> Vec<u8> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// A 16-bit mono 44.1 kHz WAV with a 440 Hz sine at half scale.
fn sine_wav(secs: u32) -> Vec<u8> {
    let rate = 44_100u32;
    let n = rate * secs;
    let mut v = Vec::with_capacity(44 + 2 * n as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + 2 * n).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&(2 * n).to_le_bytes());
    for i in 0..n {
        let x = 0.5 * (std::f32::consts::TAU * 440.0 * i as f32 / rate as f32).sin();
        v.extend_from_slice(&((x * i16::MAX as f32) as i16).to_le_bytes());
    }
    v
}

/// A stream source fed in small chunks from another thread, like a download.
fn source(name: &str, ext: &str) -> PlaybackSource {
    source_bytes(fixture(name), ext)
}

fn source_bytes(data: Vec<u8>, ext: &str) -> PlaybackSource {
    let (w, r) = progressive(Some(data.len() as u64));
    std::thread::spawn(move || {
        for chunk in data.chunks(2048) {
            if !w.write(chunk) {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        w.finish();
    });
    PlaybackSource::Stream(StreamSource {
        reader: Box::new(r),
        format_hint: Some(ext.to_string()),
        info: StreamInfo::default(),
    })
}

fn engine() -> (tokio::runtime::Runtime, Arc<Engine>) {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
    let e = Engine::new_null(rt.handle().clone(), EngineOptions { volume: 0.5, bands: 48 });
    (rt, e)
}

/// Wait for an event matching `f`, up to `timeout`.
fn wait_event(
    rx: &mut broadcast::Receiver<PlayerEvent>,
    timeout: Duration,
    f: impl Fn(&PlayerEvent) -> bool,
) -> Option<PlayerEvent> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        match rx.try_recv() {
            Ok(ev) if f(&ev) => return Some(ev),
            Ok(_) => {}
            Err(broadcast::error::TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(5)),
            Err(broadcast::error::TryRecvError::Lagged(_)) => {}
            Err(broadcast::error::TryRecvError::Closed) => return None,
        }
    }
    None
}

fn play_through(name: &str, ext: &str) {
    let (_rt, e) = engine();
    let mut rx = e.subscribe();
    let start = Instant::now();
    e.load(source(name, ext), None, true);
    assert!(
        wait_event(&mut rx, Duration::from_secs(5), |ev| *ev
            == PlayerEvent::StateChanged(PlayState::Playing))
        .is_some(),
        "{name}: never started playing"
    );
    std::thread::sleep(Duration::from_millis(300));
    let snap = e.snapshot();
    assert_eq!(snap.state, PlayState::Playing, "{name}");
    assert!(snap.position > Duration::from_millis(100), "{name}: position {:?}", snap.position);
    assert!(snap.position < Duration::from_millis(900), "{name}: position {:?}", snap.position);
    let dur = snap.duration.unwrap_or_default();
    assert!(
        dur > Duration::from_millis(950) && dur < Duration::from_millis(1100),
        "{name}: duration {dur:?}"
    );
    assert!(snap.info.is_some_and(|i| i.sample_rate.is_some()), "{name}: info");

    assert!(
        wait_event(&mut rx, Duration::from_secs(5), |ev| *ev == PlayerEvent::TrackEnded).is_some(),
        "{name}: TrackEnded not received"
    );
    let elapsed = start.elapsed();
    assert!(elapsed >= Duration::from_millis(900), "{name}: ended too early ({elapsed:?})");
    let snap = e.snapshot();
    assert_eq!(snap.state, PlayState::Stopped, "{name}");
    assert!(snap.position >= Duration::from_millis(900), "{name}: end position {:?}", snap.position);
}

#[test]
fn plays_mp3() {
    play_through("sine.mp3", "mp3");
}

#[test]
fn plays_m4a_aac() {
    play_through("sine.m4a", "m4a");
}

#[test]
fn plays_flac() {
    play_through("sine.flac", "flac");
}

#[test]
fn plays_wav() {
    play_through("sine.wav", "wav");
}

#[test]
fn plays_ogg_vorbis() {
    play_through("sine.ogg", "ogg");
}

#[test]
fn seek_reports_new_position_and_ends() {
    let (_rt, e) = engine();
    let mut rx = e.subscribe();
    e.load(source("sine.flac", "flac"), None, true);
    assert!(
        wait_event(&mut rx, Duration::from_secs(5), |ev| *ev
            == PlayerEvent::StateChanged(PlayState::Playing))
        .is_some()
    );
    e.seek(Duration::from_millis(700));
    let pos = e.snapshot().position;
    assert!(pos >= Duration::from_millis(700) && pos < Duration::from_millis(750), "after seek: {pos:?}");
    let t = Instant::now();
    assert!(wait_event(&mut rx, Duration::from_secs(5), |ev| *ev == PlayerEvent::TrackEnded).is_some());
    // ~0.3 s of audio left after the seek.
    assert!(t.elapsed() < Duration::from_millis(900), "ended after {:?}", t.elapsed());

    // Seeking after the end makes the track playable again.
    e.seek(Duration::from_millis(100));
    e.play();
    assert!(
        wait_event(&mut rx, Duration::from_secs(5), |ev| *ev
            == PlayerEvent::StateChanged(PlayState::Playing))
        .is_some()
    );
    let pos = e.snapshot().position;
    assert!(pos >= Duration::from_millis(100) && pos < Duration::from_millis(400), "replay: {pos:?}");
}

#[test]
fn pause_stops_the_clock() {
    let (_rt, e) = engine();
    let mut rx = e.subscribe();
    e.load(source("sine.wav", "wav"), None, true);
    assert!(
        wait_event(&mut rx, Duration::from_secs(5), |ev| *ev
            == PlayerEvent::StateChanged(PlayState::Playing))
        .is_some()
    );
    e.pause();
    std::thread::sleep(Duration::from_millis(50));
    let a = e.snapshot();
    assert_eq!(a.state, PlayState::Paused);
    std::thread::sleep(Duration::from_millis(200));
    let b = e.snapshot();
    assert_eq!(a.position, b.position);
    e.toggle();
    std::thread::sleep(Duration::from_millis(150));
    assert!(e.snapshot().position > b.position);
}

#[test]
fn load_without_autoplay_stays_paused() {
    let (_rt, e) = engine();
    e.load(source("sine.mp3", "mp3"), Some(Duration::from_secs(1)), false);
    std::thread::sleep(Duration::from_millis(300));
    let s = e.snapshot();
    assert_eq!(s.state, PlayState::Paused);
    assert_eq!(s.position, Duration::ZERO);
    e.stop();
    assert_eq!(e.snapshot().state, PlayState::Stopped);
}

#[test]
fn garbage_reports_error() {
    let (_rt, e) = engine();
    let mut rx = e.subscribe();
    let (w, r) = progressive(None);
    w.write(&[0x42; 4096]);
    w.finish();
    e.load(
        PlaybackSource::Stream(StreamSource {
            reader: Box::new(r),
            format_hint: None,
            info: StreamInfo::default(),
        }),
        None,
        true,
    );
    assert!(
        wait_event(&mut rx, Duration::from_secs(5), |ev| matches!(ev, PlayerEvent::Error(_))).is_some(),
        "no error event"
    );
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(e.snapshot().state, PlayState::Stopped);
}

#[test]
fn spectrum_peaks_at_440() {
    let (_rt, e) = engine();
    let mut rx = e.subscribe();
    // Longer than the 1 s fixtures: on a slow runner (the macOS CI VM) the
    // sleeps below overshoot, and a 1 s track could end before the last read.
    e.load(source_bytes(sine_wav(4), "wav"), None, true);
    assert!(
        wait_event(&mut rx, Duration::from_secs(5), |ev| *ev
            == PlayerEvent::StateChanged(PlayState::Playing))
        .is_some()
    );
    std::thread::sleep(Duration::from_millis(150));
    let mut bands = vec![0.0f32; 48];
    for _ in 0..5 {
        e.spectrum(&mut bands);
        std::thread::sleep(Duration::from_millis(30));
    }
    let peak = bands.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i);
    assert_eq!(peak, band_of(440.0, 48), "bands: {bands:?}");
    assert!(bands[peak.unwrap_or(0)] > 0.3, "bands: {bands:?}");
    // Volume must not affect the visualizer.
    e.set_volume(0.05);
    std::thread::sleep(Duration::from_millis(100));
    e.spectrum(&mut bands);
    assert!(bands[peak.unwrap_or(0)] > 0.3, "after volume change: {bands:?}");
}
