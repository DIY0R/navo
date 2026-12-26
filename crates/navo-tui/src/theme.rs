//! Colours, OKLab/OKLCH maths, accent extraction from covers and easing.
//!
//! Design rule: everything neutral, one accent. Only the accent changes with
//! the cover; neutrals are constants of the pack.
//!
//! A *pack* ([`Palette`]) is a named set of colour roles plus two traits:
//! `light` (solid light background, dark ink; never transparent) and `hud`
//! (the neon grammar: `primary → secondary` ramps, primary ink for the logo
//! and transport, glitch, data rain and the boot sequence).

use navo_core::config::UiTheme;
use navo_core::tr;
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

/// Colour roles of a pack. [`Palette::for_theme`] gives the pack of a
/// [`UiTheme`]; [`Palette::neon`] and [`Palette::calm`] are the originals.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub kind: UiTheme,
    /// Light pack: solid light background, dark ink, never transparent.
    pub light: bool,
    /// HUD grammar: ramps, primary ink, glitch, rain, boot.
    pub hud: bool,
    /// Chrome ink: the logo, frame corners, the play button, the hot lyric
    /// line and the big sign-in code. `primary` on HUD and light packs,
    /// `text` on calm.
    pub ink: Rgb,
    /// How far a cover accent is pulled toward the pack's own hue
    /// (0 = free, 1 = monochrome). CRT packs stay one colour.
    pub hue_lock: f32,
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
    /// Display name in the interface language, as the settings screen shows it.
    pub fn title(&self) -> &'static str {
        match self.kind {
            UiTheme::Neon => tr!("Неон", "Neon", "Neon"),
            UiTheme::Calm => tr!("Спокойная", "Calm", "Sokin"),
            UiTheme::Phosphor => tr!("Фосфор", "Phosphor", "Fosfor"),
            UiTheme::Amber => tr!("Янтарь", "Amber", "Qahrabo"),
            UiTheme::Synthwave => tr!("Синтвейв", "Synthwave", "Sintveyv"),
            UiTheme::Paper => tr!("Бумага", "Paper", "Qoğoz"),
            UiTheme::Day => tr!("День", "Day", "Kun"),
            UiTheme::Pastel => tr!("Пастель", "Pastel", "Pastel"),
        }
    }

    /// Dark HUD: disciplined neon on near-black.
    pub const fn neon() -> Self {
        Self {
            kind: UiTheme::Neon,
            ink: Rgb::hex(0x00E5FF),
            hue_lock: 0.0,
            light: false,
            hud: true,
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
            ink: FG,
            hue_lock: 0.0,
            light: false,
            hud: false,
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
    /// Dark: green phosphor CRT (P1). HUD grammar in two greens.
    pub const fn phosphor() -> Self {
        Self {
            kind: UiTheme::Phosphor,
            ink: Rgb::hex(0x3DFF6F),
            hue_lock: 0.8,
            light: false,
            hud: true,
            text: Rgb::hex(0xD6F5CF),
            muted: Rgb::hex(0x7FBF86),
            faint: Rgb::hex(0x4A8A58),
            line: Rgb::hex(0x10271A),
            skeleton: Rgb::hex(0x0C1D13),
            bg_solid: Rgb::hex(0x040906),
            bg_assumed: Rgb::hex(0x060B08),
            accent: Rgb::hex(0x3DFF6F),
            primary: Rgb::hex(0x3DFF6F),
            secondary: Rgb::hex(0xC8FF5A),
            ok: Rgb::hex(0x6CFFA6),
            warn: Rgb::hex(0xFFD54A),
            error: Rgb::hex(0xFF6B6B),
        }
    }
    /// Dark: amber CRT (P3). HUD grammar, amber running into orange.
    pub const fn amber() -> Self {
        Self {
            kind: UiTheme::Amber,
            ink: Rgb::hex(0xFFB000),
            hue_lock: 0.8,
            light: false,
            hud: true,
            text: Rgb::hex(0xFFE8C4),
            muted: Rgb::hex(0xD2A05A),
            faint: Rgb::hex(0x8F6A3A),
            line: Rgb::hex(0x2B1D0C),
            skeleton: Rgb::hex(0x1F150A),
            bg_solid: Rgb::hex(0x0A0603),
            bg_assumed: Rgb::hex(0x0C0804),
            accent: Rgb::hex(0xFFB000),
            primary: Rgb::hex(0xFFB000),
            secondary: Rgb::hex(0xFF7A2A),
            ok: Rgb::hex(0xA6E36A),
            warn: Rgb::hex(0xFFD54A),
            error: Rgb::hex(0xFF6464),
        }
    }
    /// Dark: synthwave sunset, deep violet with hot pink and orange.
    pub const fn synthwave() -> Self {
        Self {
            kind: UiTheme::Synthwave,
            ink: Rgb::hex(0xFF5CAD),
            hue_lock: 0.0,
            light: false,
            hud: true,
            text: Rgb::hex(0xF6ECFF),
            muted: Rgb::hex(0xB69BDA),
            faint: Rgb::hex(0x7C67A4),
            line: Rgb::hex(0x27193E),
            skeleton: Rgb::hex(0x1E1332),
            bg_solid: Rgb::hex(0x0D0716),
            bg_assumed: Rgb::hex(0x100A1C),
            accent: Rgb::hex(0xFF5CAD),
            primary: Rgb::hex(0xFF5CAD),
            secondary: Rgb::hex(0xFFA552),
            ok: Rgb::hex(0x62F0C8),
            warn: Rgb::hex(0xFFD166),
            error: Rgb::hex(0xFF6B86),
        }
    }
    /// Light: warm paper, ink and sealing-wax red.
    pub const fn paper() -> Self {
        Self {
            kind: UiTheme::Paper,
            ink: Rgb::hex(0xA6341B),
            hue_lock: 0.0,
            light: true,
            hud: false,
            text: Rgb::hex(0x2A241C),
            muted: Rgb::hex(0x6A5F50),
            faint: Rgb::hex(0x8A7E6E),
            line: Rgb::hex(0xDDD3C2),
            skeleton: Rgb::hex(0xE7DECE),
            bg_solid: Rgb::hex(0xF4EEE2),
            bg_assumed: Rgb::hex(0xF4EEE2),
            accent: Rgb::hex(0xA6341B),
            primary: Rgb::hex(0xA6341B),
            secondary: Rgb::hex(0x9A5A12),
            ok: Rgb::hex(0x24704A),
            warn: Rgb::hex(0x8F6400),
            error: Rgb::hex(0xB3261E),
        }
    }
    /// Light: cool daylight white with cobalt blue.
    pub const fn day() -> Self {
        Self {
            kind: UiTheme::Day,
            ink: Rgb::hex(0x1E54E6),
            hue_lock: 0.0,
            light: true,
            hud: false,
            text: Rgb::hex(0x121A26),
            muted: Rgb::hex(0x4F5B6E),
            faint: Rgb::hex(0x74808F),
            line: Rgb::hex(0xDDE3EC),
            skeleton: Rgb::hex(0xE7ECF3),
            bg_solid: Rgb::hex(0xF7F9FC),
            bg_assumed: Rgb::hex(0xF7F9FC),
            accent: Rgb::hex(0x1E54E6),
            primary: Rgb::hex(0x1E54E6),
            secondary: Rgb::hex(0x7A3EE8),
            ok: Rgb::hex(0x1B7F4E),
            warn: Rgb::hex(0x8A5A00),
            error: Rgb::hex(0xC62828),
        }
    }
    /// Light: soft pastel lilac with rose and sage.
    pub const fn pastel() -> Self {
        Self {
            kind: UiTheme::Pastel,
            ink: Rgb::hex(0xB0467A),
            hue_lock: 0.0,
            light: true,
            hud: false,
            text: Rgb::hex(0x3A2F45),
            muted: Rgb::hex(0x6E5F7A),
            faint: Rgb::hex(0x8E8199),
            line: Rgb::hex(0xE2D6E8),
            skeleton: Rgb::hex(0xEBE2EF),
            bg_solid: Rgb::hex(0xF5EEF8),
            bg_assumed: Rgb::hex(0xF5EEF8),
            accent: Rgb::hex(0xB0467A),
            primary: Rgb::hex(0xB0467A),
            secondary: Rgb::hex(0x46785A),
            ok: Rgb::hex(0x347254),
            warn: Rgb::hex(0x8C5E12),
            error: Rgb::hex(0xC0392B),
        }
    }
    pub const fn for_theme(kind: UiTheme) -> Self {
        match kind {
            UiTheme::Neon => Self::neon(),
            UiTheme::Calm => Self::calm(),
            UiTheme::Phosphor => Self::phosphor(),
            UiTheme::Amber => Self::amber(),
            UiTheme::Synthwave => Self::synthwave(),
            UiTheme::Paper => Self::paper(),
            UiTheme::Day => Self::day(),
            UiTheme::Pastel => Self::pastel(),
        }
    }
    /// Every pack, dark ones first (the order of the settings screen).
    pub fn all() -> impl Iterator<Item = Palette> {
        UiTheme::ALL.into_iter().map(Self::for_theme)
    }
    /// HUD grammar: ramps, primary ink, glitch, rain and the boot sequence.
    pub fn is_neon(&self) -> bool {
        self.hud
    }
    /// A cover accent made readable for this pack: lifted to neon on HUD
    /// packs, darkened to ink on light packs, lifted to ≥ 4.5:1 otherwise.
    pub fn adapt_accent(&self, c: Rgb) -> Rgb {
        let c = if self.hue_lock > 0.0 { pull_hue(c, self.primary, self.hue_lock) } else { c };
        if self.light {
            inkify(c, self.bg_assumed)
        } else if self.hud {
            neonize(c, self.bg_assumed)
        } else {
            ensure_contrast(c, self.bg_assumed, 4.5)
        }
    }
    /// Colour of frame corners and card brackets: the chrome ink on HUD and
    /// light packs, the faint grey on calm.
    pub fn corner(&self) -> Rgb {
        if self.hud || self.light { self.ink } else { self.faint }
    }
    /// Does the selected row get a `▌` edge in the accent?
    pub fn selection_edge(&self) -> bool {
        self.hud || self.light
    }
}

/// Rotate the hue of `c` toward the hue of `target` by `k` (0..=1) along
/// the shorter arc, keeping its lightness and chroma.
pub fn pull_hue(c: Rgb, target: Rgb, k: f32) -> Rgb {
    let lab = Oklab::from_rgb(c);
    let th = Oklab::from_rgb(target).hue();
    let mut d = th - lab.hue();
    while d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    }
    while d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    let h = lab.hue() + d * k.clamp(0.0, 1.0);
    lch_to_rgb_clipped(lab.l, lab.chroma(), h)
}

/// Push a colour to neon: high lightness and chroma in OKLCH, clipped to sRGB,
/// then ≥ 4.5:1 contrast on `bg`.
pub fn neonize(c: Rgb, bg: Rgb) -> Rgb {
    let lab = Oklab::from_rgb(c);
    let l = lab.l.clamp(0.78, 0.9);
    let chroma = lab.chroma().max(0.19);
    ensure_contrast(lch_to_rgb_clipped(l, chroma, lab.hue()), bg, 4.5)
}

/// Pull a colour toward ink for a light background: lightness capped so it
/// reads as a printed colour, a little chroma kept, then ≥ 4.5:1 on `bg`.
pub fn inkify(c: Rgb, bg: Rgb) -> Rgb {
    let lab = Oklab::from_rgb(c);
    let l = lab.l.min(0.55);
    let chroma = lab.chroma().clamp(0.08, 0.17);
    ensure_contrast_dark(lch_to_rgb_clipped(l, chroma, lab.hue()), bg, 4.5)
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
        // the terminal behind navo is dark: a light pack paints its own background
        let transparent = transparent && !pal.light;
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
    /// Background for full areas: `Reset` when transparent (never on a light pack).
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

/// Nearest xterm-256 index for an RGB colour (the 6×6×6 cube or the grey
/// ramp, whichever is closer). Used on terminals without 24-bit colour.
pub fn xterm256(c: Rgb) -> u8 {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    fn nearest_level(v: u8) -> usize {
        LEVELS.iter().enumerate().min_by_key(|(_, l)| (v as i32 - **l as i32).abs()).map_or(0, |(i, _)| i)
    }
    fn dist2(a: Rgb, b: Rgb) -> i32 {
        let d = |x: u8, y: u8| (x as i32 - y as i32).pow(2);
        d(a.0, b.0) + d(a.1, b.1) + d(a.2, b.2)
    }
    let (ri, gi, bi) = (nearest_level(c.0), nearest_level(c.1), nearest_level(c.2));
    let cube = Rgb(LEVELS[ri], LEVELS[gi], LEVELS[bi]);
    // grey ramp: 8, 18, … 238
    let avg = (c.0 as i32 + c.1 as i32 + c.2 as i32) / 3;
    let gi_idx = ((avg - 8 + 5) / 10).clamp(0, 23);
    let gv = (8 + 10 * gi_idx) as u8;
    let grey = Rgb(gv, gv, gv);
    if dist2(c, grey) < dist2(c, cube) { (232 + gi_idx) as u8 } else { (16 + 36 * ri + 6 * gi + bi) as u8 }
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

/// Lower OKLCH lightness until `c` has at least `ratio` contrast on `bg`
/// (the light-background counterpart of [`ensure_contrast`]).
pub fn ensure_contrast_dark(c: Rgb, bg: Rgb, ratio: f32) -> Rgb {
    let lab = Oklab::from_rgb(c);
    let (ch, h) = (lab.chroma(), lab.hue());
    let mut l = lab.l;
    let mut out = c;
    while contrast(out, bg) < ratio && l > 0.01 {
        l -= 0.01;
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
    fn xterm256_picks_cube_and_greys() {
        assert_eq!(xterm256(Rgb(0, 0, 0)), 16);
        assert_eq!(xterm256(Rgb(255, 255, 255)), 231);
        assert_eq!(xterm256(Rgb(255, 0, 0)), 196);
        assert_eq!(xterm256(Rgb(0, 0, 255)), 21);
        assert_eq!(xterm256(Rgb(128, 128, 128)), 244);
        assert_eq!(xterm256(Rgb(8, 8, 8)), 232);
        assert_eq!(xterm256(Rgb(95, 135, 175)), 67);
        // every pack keeps a distinct, solid background and readable text
        for pal in Palette::all() {
            let bg = xterm256(pal.bg_solid);
            let text = xterm256(pal.text);
            assert_ne!(bg, text, "{}", pal.title());
        }
    }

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

    /// Every pack is readable on its own background: text ≥ 7:1, muted
    /// ≥ 4.5:1, faint ≥ 3:1, accent / primary / secondary / ok / warn /
    /// error ≥ 4.5:1 (they carry text), hairlines visibly different from
    /// the background. A cover accent adapted by the pack stays ≥ 4.5:1.
    #[test]
    fn every_pack_is_readable() {
        let mut failures = Vec::new();
        for p in Palette::all() {
            for bg in [p.bg_solid, p.bg_assumed] {
                let mut check = |role: &str, c: Rgb, min: f32| {
                    let r = contrast(c, bg);
                    if r < min {
                        failures.push(format!(
                            "{}: {role} {} on {} = {r:.2} < {min}",
                            p.kind.id(),
                            c.to_hex(),
                            bg.to_hex()
                        ));
                    }
                };
                check("text", p.text, 7.0);
                check("muted", p.muted, 4.5);
                check("faint", p.faint, 3.0);
                check("accent", p.accent, 4.5);
                check("primary", p.primary, 4.5);
                check("secondary", p.secondary, 4.5);
                check("ok", p.ok, 4.5);
                check("warn", p.warn, 4.5);
                check("error", p.error, 4.5);
                check("ink", p.ink, 4.5);
                check("line", p.line, 1.15);
                check("skeleton", p.skeleton, 1.08);
            }
            assert_eq!(p.light, p.kind.is_light(), "{}", p.kind.id());
            assert_eq!(p.light, luminance(p.bg_solid) > 0.5, "{}: light packs have a light bg", p.kind.id());
            assert!(!p.title().is_empty());
            // cover accents of every hue and lightness end up readable
            for i in 0..24 {
                let h = i as f32 / 24.0 * std::f32::consts::TAU;
                for l in [0.3f32, 0.5, 0.7, 0.85] {
                    let c = lch_to_rgb_clipped(l, 0.13, h);
                    let a = p.adapt_accent(c);
                    let r = contrast(a, p.bg_assumed);
                    assert!(
                        r >= 4.5,
                        "{}: adapted accent {} → {} = {r:.2}",
                        p.kind.id(),
                        c.to_hex(),
                        a.to_hex()
                    );
                    if p.light {
                        assert!(
                            Oklab::from_rgb(a).l <= 0.6,
                            "{}: light accents are ink: {}",
                            p.kind.id(),
                            a.to_hex()
                        );
                    }
                }
            }
        }
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    }

    /// CRT packs stay monochrome: a pink cover accent lands within ~35° of
    /// the phosphor hue; a free pack keeps the cover's hue.
    #[test]
    fn crt_packs_lock_the_hue() {
        let pink = Rgb::hex(0xE0409A);
        for p in [Palette::phosphor(), Palette::amber()] {
            let a = p.adapt_accent(pink);
            let (ha, hp) = (Oklab::from_rgb(a).hue(), Oklab::from_rgb(p.primary).hue());
            let mut d = (ha - hp).abs();
            if d > std::f32::consts::PI {
                d = std::f32::consts::TAU - d;
            }
            assert!(d < 0.65, "{}: {} is {d:.2} rad from {}", p.kind.id(), a.to_hex(), p.primary.to_hex());
        }
        let free = Palette::synthwave().adapt_accent(pink);
        let d = (Oklab::from_rgb(free).hue() - Oklab::from_rgb(pink).hue()).abs();
        assert!(d < 0.2, "synthwave keeps the hue: {}", free.to_hex());
        assert_eq!(Palette::neon().ink, Palette::neon().primary);
        assert_eq!(Palette::calm().ink, Palette::calm().text);
    }

    #[test]
    fn neon_and_calm_are_unchanged() {
        // the two original packs: same roles as v0.2
        let n = Palette::neon();
        assert_eq!(
            (n.text, n.accent, n.secondary, n.bg_solid),
            (Rgb::hex(0xE8F0FF), Rgb::hex(0x00E5FF), Rgb::hex(0xFF2BD6), Rgb::hex(0x07070D))
        );
        assert!(n.is_neon() && !n.light);
        let c = Palette::calm();
        assert_eq!((c.text, c.accent, c.bg_solid), (FG, ACCENT_DEFAULT, BG_SOLID));
        assert!(!c.is_neon() && !c.light);
        assert_eq!(Palette::all().count(), UiTheme::ALL.len());
    }

    #[test]
    fn light_packs_are_never_transparent() {
        let t = Theme::with_palette(Palette::paper(), Palette::paper().accent, true, true);
        assert!(!t.transparent);
        assert_eq!(t.bg(), Palette::paper().bg_solid.color());
        let t = Theme::with_palette(Palette::neon(), Palette::neon().accent, true, true);
        assert!(t.transparent);
        assert_eq!(t.bg(), Color::Reset);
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
