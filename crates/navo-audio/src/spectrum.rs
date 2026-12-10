//! Spectrum analyzer for the visualizer.
//!
//! The audio path writes mono samples into a [`SampleTap`] (lock-free, torn
//! reads are harmless for a visualizer). The UI calls [`Analyzer::compute`]
//! ~30×/s, which copies the last [`FFT_SIZE`] samples, applies a Hann window,
//! runs a real FFT and folds the bins into log-spaced bands.

use realfft::{RealFftPlanner, RealToComplex};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::time::Instant;

/// Samples per analysis window.
pub const FFT_SIZE: usize = 2048;
/// Lowest band edge in Hz.
pub const MIN_FREQ: f32 = 40.0;
/// Highest band edge in Hz.
pub const MAX_FREQ: f32 = 16_000.0;
/// Level mapped to 0.0 (dBFS, after tilt).
const FLOOR_DB: f32 = -66.0;
/// Level mapped to 1.0 (dBFS, after tilt).
const CEIL_DB: f32 = -6.0;
/// Tilt in dB per octave relative to 1 kHz, so highs aren't always empty.
const TILT_DB_PER_OCTAVE: f32 = 3.0;
/// Release time constant (seconds) of the smoothing.
const RELEASE_SECS: f32 = 0.22;
/// Fraction of the distance covered per frame when the level rises.
const ATTACK: f32 = 0.75;

const TAP_LEN: usize = 4096;

/// Lock-free ring of the most recent mono samples.
pub struct SampleTap {
    buf: Box<[AtomicU32]>,
    pos: AtomicUsize,
    rate: AtomicU32,
}

impl SampleTap {
    pub fn new(rate: u32) -> Arc<Self> {
        Arc::new(Self {
            buf: (0..TAP_LEN).map(|_| AtomicU32::new(0)).collect(),
            pos: AtomicUsize::new(0),
            rate: AtomicU32::new(rate),
        })
    }

    pub fn set_rate(&self, rate: u32) {
        self.rate.store(rate, Ordering::Relaxed);
    }

    pub fn rate(&self) -> u32 {
        self.rate.load(Ordering::Relaxed)
    }

    /// Append samples (real-time safe: no locks, no allocation).
    pub fn push_slice(&self, samples: &[f32]) {
        let mut pos = self.pos.load(Ordering::Relaxed);
        for &s in samples {
            self.buf[pos % TAP_LEN].store(s.to_bits(), Ordering::Relaxed);
            pos = pos.wrapping_add(1);
        }
        self.pos.store(pos, Ordering::Release);
    }

    pub fn push(&self, sample: f32) {
        let pos = self.pos.load(Ordering::Relaxed);
        self.buf[pos % TAP_LEN].store(sample.to_bits(), Ordering::Relaxed);
        self.pos.store(pos.wrapping_add(1), Ordering::Release);
    }

    /// Copy the newest `out.len()` samples (oldest first).
    pub fn latest(&self, out: &mut [f32]) {
        let end = self.pos.load(Ordering::Acquire);
        let n = out.len().min(TAP_LEN);
        let start = end.wrapping_sub(n);
        for (i, o) in out.iter_mut().take(n).enumerate() {
            *o = f32::from_bits(self.buf[start.wrapping_add(i) % TAP_LEN].load(Ordering::Relaxed));
        }
    }

    pub fn clear(&self) {
        for s in self.buf.iter() {
            s.store(0, Ordering::Relaxed);
        }
    }
}

/// `bands + 1` log-spaced edges from [`MIN_FREQ`] to [`MAX_FREQ`].
pub fn band_edges(bands: usize) -> Vec<f32> {
    if bands == 0 {
        return Vec::new();
    }
    let ratio = (MAX_FREQ / MIN_FREQ).ln();
    (0..=bands).map(|i| MIN_FREQ * (ratio * i as f32 / bands as f32).exp()).collect()
}

/// Index of the band containing `freq`, if it is in range.
pub fn band_of(freq: f32, bands: usize) -> Option<usize> {
    if bands == 0 || !(MIN_FREQ..MAX_FREQ).contains(&freq) {
        return None;
    }
    let t = (freq / MIN_FREQ).ln() / (MAX_FREQ / MIN_FREQ).ln();
    Some(((t * bands as f32) as usize).min(bands - 1))
}

/// Map a level in dBFS (already tilted) to 0..=1.
pub fn db_to_level(db: f32) -> f32 {
    ((db - FLOOR_DB) / (CEIL_DB - FLOOR_DB)).clamp(0.0, 1.0)
}

/// Turns tap samples into smoothed band levels.
pub struct Analyzer {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    input: Vec<f32>,
    spectrum: Vec<realfft::num_complex::Complex<f32>>,
    scratch: Vec<realfft::num_complex::Complex<f32>>,
    mags: Vec<f32>,
    smoothed: Vec<f32>,
    last: Option<Instant>,
}

impl Default for Analyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl Analyzer {
    pub fn new() -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE);
        let window = (0..FFT_SIZE)
            .map(|i| {
                let x = std::f32::consts::TAU * i as f32 / (FFT_SIZE - 1) as f32;
                0.5 - 0.5 * x.cos()
            })
            .collect();
        Self {
            input: fft.make_input_vec(),
            spectrum: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
            window,
            mags: vec![0.0; FFT_SIZE / 2 + 1],
            smoothed: Vec::new(),
            last: None,
        }
    }

    /// Reset the smoothing state (e.g. on track change).
    pub fn reset(&mut self) {
        self.smoothed.iter_mut().for_each(|v| *v = 0.0);
    }

    /// Analyze the newest samples of `tap` (or silence if `None`) into `bands`.
    pub fn compute(&mut self, tap: Option<&SampleTap>, bands: &mut [f32]) {
        let now = Instant::now();
        let dt = self.last.map_or(1.0 / 30.0, |l| now.duration_since(l).as_secs_f32()).clamp(0.001, 0.5);
        self.last = Some(now);
        if self.smoothed.len() != bands.len() {
            self.smoothed = vec![0.0; bands.len()];
        }

        let raw = match tap {
            Some(tap) => {
                self.analyze(tap);
                self.fold(bands.len(), tap.rate().max(1) as f32)
            }
            None => vec![0.0; bands.len()],
        };

        let release = 1.0 - (-dt / RELEASE_SECS).exp();
        for ((out, sm), target) in bands.iter_mut().zip(self.smoothed.iter_mut()).zip(raw) {
            if target > *sm {
                *sm += (target - *sm) * ATTACK;
            } else {
                *sm += (target - *sm) * release;
            }
            if *sm < 1e-3 {
                *sm = 0.0;
            }
            *out = sm.clamp(0.0, 1.0);
        }
    }

    fn analyze(&mut self, tap: &SampleTap) {
        tap.latest(&mut self.input);
        for (s, w) in self.input.iter_mut().zip(&self.window) {
            *s *= w;
        }
        if self.fft.process_with_scratch(&mut self.input, &mut self.spectrum, &mut self.scratch).is_err() {
            self.mags.iter_mut().for_each(|m| *m = 0.0);
            return;
        }
        // Full-scale sine through a Hann window peaks at N/4.
        let norm = 4.0 / FFT_SIZE as f32;
        for (m, c) in self.mags.iter_mut().zip(&self.spectrum) {
            *m = c.norm() * norm;
        }
    }

    /// Fold FFT magnitudes into `n` log-spaced bands, returning 0..=1 levels.
    fn fold(&self, n: usize, rate: f32) -> Vec<f32> {
        let edges = band_edges(n);
        let bin_hz = rate / FFT_SIZE as f32;
        let max_bin = self.mags.len() - 1;
        (0..n)
            .map(|b| {
                let (lo, hi) = (edges[b], edges[b + 1]);
                let lo_bin = (lo / bin_hz).ceil() as usize;
                let hi_bin = ((hi / bin_hz).floor() as usize).min(max_bin);
                let mag = if lo_bin <= hi_bin && lo_bin <= max_bin {
                    self.mags[lo_bin..=hi_bin].iter().copied().fold(0.0, f32::max)
                } else {
                    // Band narrower than a bin: interpolate at its centre.
                    let pos = ((lo * hi).sqrt() / bin_hz).min(max_bin as f32);
                    let i = pos.floor() as usize;
                    let j = (i + 1).min(max_bin);
                    let f = pos - i as f32;
                    self.mags[i] * (1.0 - f) + self.mags[j] * f
                };
                if mag <= 1e-9 {
                    return 0.0;
                }
                let centre = (lo * hi).sqrt();
                let tilt = TILT_DB_PER_OCTAVE * (centre / 1000.0).log2();
                db_to_level(20.0 * mag.log10() + tilt)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_are_log_spaced() {
        let e = band_edges(48);
        assert_eq!(e.len(), 49);
        assert!((e[0] - MIN_FREQ).abs() < 1e-3);
        assert!((e[48] - MAX_FREQ).abs() < 0.5);
        let r0 = e[1] / e[0];
        for w in e.windows(2) {
            assert!(w[1] > w[0]);
            assert!((w[1] / w[0] - r0).abs() < 1e-3);
        }
        assert!(band_edges(0).is_empty());
    }

    #[test]
    fn band_lookup_matches_edges() {
        for bands in [1usize, 16, 48, 64] {
            let e = band_edges(bands);
            for f in [40.0f32, 100.0, 440.0, 1000.0, 5000.0, 15_999.0] {
                let b = band_of(f, bands).unwrap_or(usize::MAX);
                assert!(e[b] <= f * 1.0001 && f < e[b + 1] * 1.0001, "f={f} bands={bands} b={b}");
            }
        }
        assert_eq!(band_of(20.0, 48), None);
        assert_eq!(band_of(20_000.0, 48), None);
        assert_eq!(band_of(100.0, 0), None);
    }

    #[test]
    fn db_mapping_clamps() {
        assert_eq!(db_to_level(-200.0), 0.0);
        assert_eq!(db_to_level(10.0), 1.0);
        assert!((db_to_level((FLOOR_DB + CEIL_DB) / 2.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn sine_peaks_in_its_band() {
        let rate = 48_000;
        let tap = SampleTap::new(rate);
        let samples: Vec<f32> = (0..FFT_SIZE * 2)
            .map(|i| 0.5 * (std::f32::consts::TAU * 1000.0 * i as f32 / rate as f32).sin())
            .collect();
        tap.push_slice(&samples);
        let mut an = Analyzer::new();
        let mut bands = vec![0.0; 48];
        an.compute(Some(&tap), &mut bands);
        let peak = bands.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i);
        assert_eq!(peak, band_of(1000.0, 48));
        assert!(bands[peak.unwrap_or(0)] > 0.5);
    }

    #[test]
    fn silence_is_zero() {
        let tap = SampleTap::new(48_000);
        let mut an = Analyzer::new();
        let mut bands = vec![1.0; 32];
        an.compute(Some(&tap), &mut bands);
        assert!(bands.iter().all(|&b| b == 0.0));
        an.compute(None, &mut bands);
        assert!(bands.iter().all(|&b| b == 0.0));
    }
}
