//! Colours, OKLab/OKLCH maths, accent extraction from covers and easing.
//!
//! Design rule: everything neutral, one accent. Only the accent changes with
//! the cover; neutrals are constants.

use navo_core::config::UiTheme;
use ratatui::style::Color;

/// sRGB colour, 8 bits per channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const fn hex(v: u32) -> Self {
        Self((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }
    pub fn color(self) -> Color {
        Color::Rgb(self.0, self.1, self.2)
    }
    /// Parse `#RRGGBB` / `RRGGBB`.
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('#');
        if s.len() != 6 || !s.is_ascii() {
            return None;
        }
        let v = u32::from_str_radix(s, 16).ok()?;
        Some(Self::hex(v))
    }
    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }
    /// Linear blend in sRGB space (`t` = 0 → self, 1 → other).
    pub fn mix(self, other: Rgb, t: f32) -> Rgb {
        let t = t.clamp(0.0, 1.0);
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8;
        Rgb(m(self.0, other.0), m(self.1, other.1), m(self.2, other.2))
    }
    /// Perceptual blend in OKLab.
    pub fn mix_oklab(self, other: Rgb, t: f32) -> Rgb {
        let a = Oklab::from_rgb(self);
        let b = Oklab::from_rgb(other);
        let t = t.clamp(0.0, 1.0);
        Oklab { l: a.l + (b.l - a.l) * t, a: a.a + (b.a - a.a) * t, b: a.b + (b.b - a.b) * t }.to_rgb()
    }
    pub fn from_color(c: Color) -> Option<Rgb> {
        match c {
            Color::Rgb(r, g, b) => Some(Rgb(r, g, b)),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------- palette

// The calm preset as constants: `art.rs` and tests use them directly.

/// Primary text (calm).
pub const FG: Rgb = Rgb::hex(0xEDEEF2);
/// Secondary text (calm).
pub const MUTED: Rgb = Rgb::hex(0x9BA1AE);
/// Tertiary text, hints (calm).
pub const FAINT: Rgb = Rgb::hex(0x6B7180);
/// Hairline dividers and empty progress track (calm).
pub const LINE: Rgb = Rgb::hex(0x252933);
/// Skeleton placeholder blocks (calm).
pub const SKELETON: Rgb = Rgb::hex(0x1B1E26);
/// Solid background when `ui.transparent = false` (calm).
pub const BG_SOLID: Rgb = Rgb::hex(0x08090D);
/// What we assume is behind a transparent terminal (for blending maths and screenshots).
pub const BG_ASSUMED: Rgb = Rgb::hex(0x0B0D12);
/// Default accent: cobalt (calm).
pub const ACCENT_DEFAULT: Rgb = Rgb::hex(0x6E83FF);
/// Errors (calm).
pub const ERROR: Rgb = Rgb::hex(0xF2777A);

/// Cross-fade length of the accent.
pub const ACCENT_FADE_SECS: f64 = 0.4;

/// Colour roles of a theme. Two presets: [`Palette::neon`] and [`Palette::calm`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub kind: UiTheme,
    /// Primary text.
    pub text: Rgb,
    /// Secondary text.
    pub muted: Rgb,
    /// Tertiary text, hints, column headers.
    pub faint: Rgb,
    /// Hairlines, empty tracks.
    pub line: Rgb,
    /// Skeleton placeholder blocks.
    pub skeleton: Rgb,
    /// Solid background when `ui.transparent = false`.
    pub bg_solid: Rgb,
    /// Assumed background behind a transparent terminal.
    pub bg_assumed: Rgb,
    /// Default accent when the cover gives none.
    pub accent: Rgb,
    /// Structure / primary emphasis (neon: cyan).
    pub primary: Rgb,
    /// Secondary emphasis, ramp end (neon: magenta).
    pub secondary: Rgb,
    /// Live / ok (neon: acid green).
    pub ok: Rgb,
    pub warn: Rgb,
    pub error: Rgb,
}

impl Palette {
    /// Dark HUD: disciplined neon on near-black.
    pub const fn neon() -> Self {
        Self {
            kind: UiTheme::Neon,
            text: Rgb::hex(0xE8F0FF),
            muted: Rgb::hex(0x8A96B8),
            faint: Rgb::hex(0x56628A),
            line: Rgb::hex(0x1B2236),
            skeleton: Rgb::hex(0x141A2B),
            bg_solid: Rgb::hex(0x07070D),
            bg_assumed: Rgb::hex(0x090A12),
            accent: Rgb::hex(0x00E5FF),
            primary: Rgb::hex(0x00E5FF),
            secondary: Rgb::hex(0xFF2BD6),
            ok: Rgb::hex(0xB6FF3B),
            warn: Rgb::hex(0xFFD23F),
            error: Rgb::hex(0xFF3B6B),
        }
    }
    /// The v0.1 look: neutral greys, one cobalt accent.
    pub const fn calm() -> Self {
        Self {
            kind: UiTheme::Calm,
            text: FG,
            muted: MUTED,
            faint: FAINT,
            line: LINE,
            skeleton: SKELETON,
            bg_solid: BG_SOLID,
            bg_assumed: BG_ASSUMED,
            accent: ACCENT_DEFAULT,
            primary: ACCENT_DEFAULT,
            secondary: Rgb::hex(0x9B8CFF),
            ok: Rgb::hex(0x6FD39A),
            warn: Rgb::hex(0xE8C468),
            error: ERROR,
        }
    }
    pub const fn for_theme(kind: UiTheme) -> Self {
        match kind {
            UiTheme::Neon => Self::neon(),
            UiTheme::Calm => Self::calm(),
        }
    }
    pub fn is_neon(&self) -> bool {
        self.kind == UiTheme::Neon
    }
}

/// Push a colour to neon: high lightness and chroma in OKLCH, clipped to sRGB,
/// then ≥ 4.5:1 contrast on `bg`.
pub fn neonize(c: Rgb, bg: Rgb) -> Rgb {
    let lab = Oklab::from_rgb(c);
    let l = lab.l.clamp(0.78, 0.9);
    let chroma = lab.chroma().max(0.19);
    ensure_contrast(lch_to_rgb_clipped(l, chroma, lab.hue()), bg, 4.5)
}

/// The live theme: a palette + an animated accent.
#[derive(Debug, Clone)]
pub struct Theme {
    pub pal: Palette,
    pub transparent: bool,
    /// Motion allowed (`ui.animations`).
    pub animations: bool,
    from: Rgb,
    to: Rgb,
    started: f64,
    /// Accent at the current frame (updated by [`Theme::tick`]).
    pub accent: Rgb,
    /// `primary → secondary` OKLab ramp, precomputed: it is sampled per cell
    /// per frame by the progress bar, the visualizer and the selection.
    ramp: [Rgb; RAMP_STEPS],
}

const RAMP_STEPS: usize = 64;

impl Theme {
    pub fn new(accent: Rgb, transparent: bool) -> Self {
        Self::with_palette(Palette::calm(), accent, transparent, true)
    }
    pub fn with_palette(pal: Palette, accent: Rgb, transparent: bool, animations: bool) -> Self {
        let mut ramp = [pal.primary; RAMP_STEPS];
        for (i, c) in ramp.iter_mut().enumerate() {
            *c = pal.primary.mix_oklab(pal.secondary, i as f32 / (RAMP_STEPS - 1) as f32);
        }
        Self {
            pal,
            transparent,
            animations,
            from: accent,
            to: accent,
            started: f64::NEG_INFINITY,
            accent,
            ramp,
        }
    }
    /// Neon theme with motion: glitch, rain, decrypt.
    pub fn fx(&self) -> bool {
        self.pal.is_neon() && self.animations
    }
    /// Start a cross-fade to `target` at time `now` (seconds).
    pub fn set_accent(&mut self, target: Rgb, now: f64) {
        if target == self.to {
            return;
        }
        self.from = self.accent;
        self.to = target;
        self.started = now;
    }
    pub fn target(&self) -> Rgb {
        self.to
    }
    /// Advance the cross-fade. Returns true while animating.
    pub fn tick(&mut self, now: f64) -> bool {
        let p = ((now - self.started) / ACCENT_FADE_SECS).clamp(0.0, 1.0);
        let e = ease_out(p) as f32;
        self.accent = if p >= 1.0 { self.to } else { self.from.mix_oklab(self.to, e) };
        p < 1.0
    }
    /// Background for full areas: `Reset` when transparent.
    pub fn bg(&self) -> Color {
        if self.transparent { Color::Reset } else { self.pal.bg_solid.color() }
    }
    /// The background colour used for blending maths.
    pub fn bg_rgb(&self) -> Rgb {
        if self.transparent { self.pal.bg_assumed } else { self.pal.bg_solid }
    }
    /// Accent blended toward the background: `amount` = 1 → pure accent.
    pub fn accent_dim(&self, amount: f32) -> Rgb {
        self.bg_rgb().mix(self.accent, amount)
    }
    /// Any colour blended toward the background.
    pub fn dim(&self, c: Rgb, amount: f32) -> Rgb {
        self.bg_rgb().mix(c, amount)
    }
    /// Background of the selected row (flat).
    pub fn selection_bg(&self, strength: f32) -> Rgb {
        self.bg_rgb().mix(self.accent, 0.16 * strength.clamp(0.0, 1.0))
    }
    /// Background of the selected row at horizontal position `frac` (0 = left
    /// edge, 1 = right edge): neon rows fade to the right.
    pub fn selection_ramp(&self, strength: f32, frac: f32) -> Rgb {
        let s = strength.clamp(0.0, 1.0);
        if !self.pal.is_neon() {
            return self.selection_bg(s);
        }
        let fall = (1.0 - frac.clamp(0.0, 1.0)).powf(1.6);
        self.bg_rgb().mix(self.accent, (0.04 + 0.2 * fall) * s)
    }
    /// Colour along the primary → secondary ramp (`t` = 0 → primary).
    pub fn ramp(&self, t: f32) -> Rgb {
        let x = t.clamp(0.0, 1.0) * (RAMP_STEPS - 1) as f32;
        let i = x as usize;
        let a = self.ramp[i.min(RAMP_STEPS - 1)];
        let b = self.ramp[(i + 1).min(RAMP_STEPS - 1)];
        a.mix(b, x - i as f32)
    }
}

// ---------------------------------------------------------------- easing

/// `cubic-bezier(0.22, 1, 0.36, 1)` – the ease-out used for every transition.
pub fn ease_out(t: f64) -> f64 {
    cubic_bezier(0.22, 1.0, 0.36, 1.0, t)
}

/// CSS-style cubic bezier timing function.
pub fn cubic_bezier(x1: f64, y1: f64, x2: f64, y2: f64, x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.0 || x >= 1.0 {
        return x;
    }
    let bez = |a: f64, b: f64, t: f64| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    // bisection on x(t) – robust and plenty fast for UI use
    let (mut lo, mut hi) = (0.0, 1.0);
    let mut t = x;
    for _ in 0..40 {
        let v = bez(x1, x2, t);
        if (v - x).abs() < 1e-6 {
            break;
        }
        if v < x {
            lo = t;
        } else {
            hi = t;
        }
        t = (lo + hi) / 2.0;
    }
    bez(y1, y2, t)
}

// ---------------------------------------------------------------- OKLab

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklab {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

fn srgb_to_linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

impl Oklab {
    pub fn from_rgb(c: Rgb) -> Self {
        Self::from_linear(srgb_to_linear(c.0), srgb_to_linear(c.1), srgb_to_linear(c.2))
    }
    fn from_linear(r: f32, g: f32, b: f32) -> Self {
        let l = 0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b;
        let m = 0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b;
        let s = 0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b;
        let (l, m, s) = (l.cbrt(), m.cbrt(), s.cbrt());
        Self {
            l: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            a: 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
            b: 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
        }
    }
    /// Linear sRGB, possibly out of gamut.
    fn to_linear(self) -> [f32; 3] {
        let l = self.l + 0.396_337_78 * self.a + 0.215_803_76 * self.b;
        let m = self.l - 0.105_561_346 * self.a - 0.063_854_17 * self.b;
        let s = self.l - 0.089_484_18 * self.a - 1.291_485_5 * self.b;
        let (l, m, s) = (l * l * l, m * m * m, s * s * s);
        [
            4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
            -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
            -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
        ]
    }
    pub fn in_gamut(self) -> bool {
        self.to_linear().iter().all(|c| (-0.0005..=1.0005).contains(c))
    }
    pub fn to_rgb(self) -> Rgb {
        let [r, g, b] = self.to_linear();
        let q = |c: f32| (linear_to_srgb(c.clamp(0.0, 1.0)) * 255.0).round().clamp(0.0, 255.0) as u8;
        Rgb(q(r), q(g), q(b))
    }
    pub fn chroma(self) -> f32 {
        (self.a * self.a + self.b * self.b).sqrt()
    }
    pub fn hue(self) -> f32 {
        self.b.atan2(self.a)
    }
    pub fn from_lch(l: f32, c: f32, h: f32) -> Self {
        Self { l, a: c * h.cos(), b: c * h.sin() }
    }
    fn dist2(self, o: Oklab) -> f32 {
        let (dl, da, db) = (self.l - o.l, self.a - o.a, self.b - o.b);
        dl * dl + da * da + db * db
    }
}

/// OKLCH colour reduced in chroma until it fits sRGB.
pub fn lch_to_rgb_clipped(l: f32, c: f32, h: f32) -> Rgb {
    let mut c = c;
    loop {
        let lab = Oklab::from_lch(l, c, h);
        if lab.in_gamut() || c <= 0.0 {
            return lab.to_rgb();
        }
        c -= 0.005;
    }
}

/// WCAG relative luminance.
pub fn luminance(c: Rgb) -> f32 {
    0.2126 * srgb_to_linear(c.0) + 0.7152 * srgb_to_linear(c.1) + 0.0722 * srgb_to_linear(c.2)
}

/// WCAG contrast ratio (1..=21).
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Raise OKLCH lightness until `c` has at least `ratio` contrast on `bg`.
pub fn ensure_contrast(c: Rgb, bg: Rgb, ratio: f32) -> Rgb {
    let lab = Oklab::from_rgb(c);
    let (ch, h) = (lab.chroma(), lab.hue());
    let mut l = lab.l;
    let mut out = c;
    while contrast(out, bg) < ratio && l < 0.99 {
        l += 0.01;
        out = lch_to_rgb_clipped(l, ch, h);
    }
    out
}

/// Pick a calm, vivid accent from a cover image (RGB pixels, any size).
///
/// k-means in OKLab, choose the cluster with the best mix of chroma and
/// population, tame neon chroma, then enforce ≥ 4.5:1 contrast on `bg`.
/// Returns `None` for colourless (greyscale) covers.
pub fn extract_accent(pixels: &[Rgb], bg: Rgb) -> Option<Rgb> {
    if pixels.is_empty() {
        return None;
    }
    // subsample to ≤ 2048 points
    let step = (pixels.len() / 2048).max(1);
    let pts: Vec<Oklab> = pixels.iter().step_by(step).map(|&p| Oklab::from_rgb(p)).collect();
    let k = 6.min(pts.len());
    // deterministic init: spread over points sorted by hue/chroma
    let mut sorted = pts.clone();
    sorted.sort_by(|a, b| a.l.total_cmp(&b.l).then(a.hue().total_cmp(&b.hue())));
    let mut centers: Vec<Oklab> =
        (0..k).map(|i| sorted[(i * sorted.len()) / k + sorted.len() / (2 * k)]).collect();
    let mut assign = vec![0usize; pts.len()];
    for _ in 0..12 {
        for (i, p) in pts.iter().enumerate() {
            let mut best = (f32::MAX, 0);
            for (j, c) in centers.iter().enumerate() {
                let d = p.dist2(*c);
                if d < best.0 {
                    best = (d, j);
                }
            }
            assign[i] = best.1;
        }
        let mut sums = vec![(0.0f32, 0.0f32, 0.0f32, 0usize); k];
        for (p, &j) in pts.iter().zip(&assign) {
            let s = &mut sums[j];
            s.0 += p.l;
            s.1 += p.a;
            s.2 += p.b;
            s.3 += 1;
        }
        for (c, s) in centers.iter_mut().zip(&sums) {
            if s.3 > 0 {
                let n = s.3 as f32;
                *c = Oklab { l: s.0 / n, a: s.1 / n, b: s.2 / n };
            }
        }
    }
    let mut counts = vec![0usize; k];
    for &j in &assign {
        counts[j] += 1;
    }
    let total = pts.len() as f32;
    let best = centers
        .iter()
        .zip(&counts)
        .filter(|(_, n)| **n > 0)
        .map(|(c, n)| {
            let share = *n as f32 / total;
            // too dark / too bright clusters read badly as an accent
            let l_pen = if c.l < 0.2 || c.l > 0.97 { 0.3 } else { 1.0 };
            (c.chroma() * (0.25 + share.sqrt()) * l_pen, *c)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))?;
    let c = best.1;
    if c.chroma() < 0.035 {
        return None;
    }
    // vivid but not neon
    let chroma = c.chroma().clamp(0.10, 0.165);
    let l = c.l.clamp(0.62, 0.82);
    let rgb = lch_to_rgb_clipped(l, chroma, c.hue());
    Some(ensure_contrast(rgb, bg, 4.5))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oklab_roundtrip() {
        for c in [Rgb(0, 0, 0), Rgb(255, 255, 255), Rgb(110, 131, 255), Rgb(30, 215, 96), Rgb(200, 10, 40)] {
            let back = Oklab::from_rgb(c).to_rgb();
            let d = (c.0 as i32 - back.0 as i32).abs()
                + (c.1 as i32 - back.1 as i32).abs()
                + (c.2 as i32 - back.2 as i32).abs();
            assert!(d <= 3, "{c:?} → {back:?}");
        }
    }

    #[test]
    fn contrast_values() {
        assert!((contrast(Rgb(0, 0, 0), Rgb(255, 255, 255)) - 21.0).abs() < 0.1);
        assert!(contrast(ACCENT_DEFAULT, BG_ASSUMED) >= 4.5);
        assert!(contrast(FAINT, BG_ASSUMED) >= 3.0);
    }

    #[test]
    fn ensure_contrast_lifts_dark_colours() {
        let dark = Rgb(40, 20, 90);
        let out = ensure_contrast(dark, BG_ASSUMED, 4.5);
        assert!(contrast(out, BG_ASSUMED) >= 4.5);
    }

    #[test]
    fn extracts_dominant_vivid_colour() {
        // mostly dark grey with a red patch
        let mut px = vec![Rgb(30, 30, 34); 900];
        px.extend(vec![Rgb(220, 40, 50); 300]);
        let acc = extract_accent(&px, BG_ASSUMED).expect("accent");
        let lab = Oklab::from_rgb(acc);
        assert!(acc.0 > acc.1 && acc.0 > acc.2, "should be reddish: {acc:?}");
        assert!(lab.chroma() <= 0.17, "not neon");
        assert!(contrast(acc, BG_ASSUMED) >= 4.5);
    }

    #[test]
    fn greyscale_cover_has_no_accent() {
        let px: Vec<Rgb> =
            (0..1000).map(|i| Rgb((i % 255) as u8, (i % 255) as u8, (i % 255) as u8)).collect();
        assert_eq!(extract_accent(&px, BG_ASSUMED), None);
    }

    #[test]
    fn easing_is_monotonic_and_bounded() {
        let mut last = 0.0;
        for i in 0..=100 {
            let v = ease_out(i as f64 / 100.0);
            assert!(v >= last - 1e-9 && v <= 1.0 + 1e-9);
            last = v;
        }
        assert!(ease_out(0.5) > 0.8, "strong ease-out");
    }

    #[test]
    fn neon_palette_is_readable() {
        let p = Palette::neon();
        for c in [p.text, p.muted, p.accent, p.primary, p.secondary, p.ok, p.warn, p.error] {
            assert!(contrast(c, p.bg_assumed) >= 4.5, "{c:?} on neon bg");
        }
        assert!(contrast(p.faint, p.bg_assumed) >= 3.0);
        let n = neonize(Rgb(90, 60, 120), p.bg_assumed);
        assert!(Oklab::from_rgb(n).l >= 0.75, "neon accents are bright: {n:?}");
        assert!(contrast(n, p.bg_assumed) >= 4.5);
    }

    #[test]
    fn theme_crossfade() {
        let mut t = Theme::new(ACCENT_DEFAULT, true);
        t.set_accent(Rgb(255, 0, 0), 10.0);
        t.tick(10.0);
        assert_eq!(t.accent, ACCENT_DEFAULT);
        assert!(t.tick(10.2));
        assert_ne!(t.accent, ACCENT_DEFAULT);
        assert!(!t.tick(10.5));
        assert_eq!(t.accent, Rgb(255, 0, 0));
    }
}
