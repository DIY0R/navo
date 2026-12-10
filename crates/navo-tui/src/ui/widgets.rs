//! Drawing primitives shared by all screens. Everything that puts text on the
//! grid goes through [`put`], which cleans emoji and truncates by grapheme.

use crate::text;
use crate::theme::{Rgb, Theme};
use navo_core::config::VisualizerStyle;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

pub fn fg(c: Rgb) -> Style {
    Style::new().fg(c.color())
}
pub fn bold(c: Rgb) -> Style {
    Style::new().fg(c.color()).add_modifier(Modifier::BOLD)
}

/// Write `s` at (x, y), clipped to `max` columns. Returns the x after the text.
pub fn put(buf: &mut Buffer, x: u16, y: u16, s: &str, max: u16, style: Style) -> u16 {
    let area = buf.area;
    if y >= area.bottom() || y < area.y || x >= area.right() || max == 0 {
        return x;
    }
    let max = max.min(area.right() - x);
    let t = text::truncate(s, max as usize);
    buf.set_stringn(x, y, &t, max as usize, style).0
}

/// Right-aligned text ending at `right` (exclusive). Returns the start x.
pub fn put_right(buf: &mut Buffer, right: u16, y: u16, s: &str, style: Style) -> u16 {
    let s = text::clean(s);
    let w = text::width(&s) as u16;
    let x = right.saturating_sub(w);
    put(buf, x, y, &s, w, style);
    x
}

/// Centred text in `area` row `y`.
pub fn put_center(buf: &mut Buffer, area: Rect, y: u16, s: &str, style: Style) {
    let s = text::clean(s);
    let w = (text::width(&s) as u16).min(area.width);
    let x = area.x + (area.width - w) / 2;
    put(buf, x, y, &s, w, style);
}

/// Several styled spans in a row. Returns the end x.
pub fn spans(buf: &mut Buffer, x: u16, y: u16, max_right: u16, parts: &[(&str, Style)]) -> u16 {
    let mut cx = x;
    for (s, st) in parts {
        if cx >= max_right {
            break;
        }
        cx = put(buf, cx, y, s, max_right - cx, *st);
    }
    cx
}

pub fn spans_width(parts: &[(&str, Style)]) -> u16 {
    parts.iter().map(|(s, _)| text::width(&text::clean(s)) as u16).sum()
}

pub fn fill(buf: &mut Buffer, area: Rect, bg: Color) {
    let area = area.intersection(buf.area);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            if let Some(c) = buf.cell_mut((x, y)) {
                c.reset();
                c.set_bg(bg);
            }
        }
    }
}

/// Paint the background of `area` without touching symbols. For the
/// whole-frame clear: the frame buffer is already reset, and ratatui's
/// `set_style` is the cheap path for thousands of cells.
pub fn paint_bg(buf: &mut Buffer, area: Rect, bg: Color) {
    buf.set_style(area, Style::new().bg(bg));
}

/// Put one character with a colour (no-op outside the buffer).
pub fn cell(buf: &mut Buffer, x: u16, y: u16, ch: char, c: Rgb) {
    if let Some(cell) = buf.cell_mut((x, y)) {
        cell.set_char(ch).set_fg(c.color());
    }
}

/// Horizontal hairline.
pub fn hline(buf: &mut Buffer, x: u16, y: u16, w: u16, c: Rgb) {
    for i in 0..w {
        cell(buf, x + i, y, '─', c);
    }
}

/// Vertical hairline.
pub fn vline(buf: &mut Buffer, x: u16, y: u16, h: u16, c: Rgb) {
    for i in 0..h {
        cell(buf, x, y + i, '│', c);
    }
}

/// `──┤ label ├──` : set `label` into an existing hairline at `label_x`,
/// keeping it left of `max_right`. Returns the x after the closing bracket.
pub fn framed_label(
    buf: &mut Buffer,
    y: u16,
    label_x: u16,
    max_right: u16,
    parts: &[(&str, Style)],
    line: Rgb,
) -> u16 {
    let lw = spans_width(parts);
    if lw == 0 || label_x + lw + 4 > max_right {
        return label_x;
    }
    cell(buf, label_x, y, '┤', line);
    cell(buf, label_x + 1, y, ' ', line);
    let end = spans(buf, label_x + 2, y, max_right, parts);
    cell(buf, end, y, ' ', line);
    cell(buf, end + 1, y, '├', line);
    end + 2
}

/// `// label` section header in the HUD typography.
pub fn section(buf: &mut Buffer, x: u16, y: u16, max: u16, label: &str, th: &Theme) -> u16 {
    let p = &th.pal;
    let x1 = put(buf, x, y, "//", 2, fg(p.faint));
    put(buf, x1 + 1, y, label, max.saturating_sub(3), fg(p.muted))
}

/// `[key] label` keycap hint. Returns the end x.
pub fn keycap(buf: &mut Buffer, x: u16, y: u16, max_right: u16, key: &str, label: &str, th: &Theme) -> u16 {
    let p = &th.pal;
    let parts = [
        ("[", fg(p.faint)),
        (key, fg(p.muted)),
        ("]", fg(p.faint)),
        (" ", fg(p.faint)),
        (label, fg(p.faint)),
    ];
    spans(buf, x, y, max_right, &parts)
}

pub fn keycap_width(key: &str, label: &str) -> u16 {
    (text::width(key) + text::width(label) + 3) as u16
}

/// Floating overlay card: hairline border with HUD corner brackets, solid background.
pub fn card(buf: &mut Buffer, area: Rect, th: &Theme) {
    let p = &th.pal;
    let bg = th.bg_rgb().mix(p.text, 0.035);
    fill(buf, area, bg.color());
    let (l, r, t, b) = (area.left(), area.right() - 1, area.top(), area.bottom() - 1);
    let line = p.line.mix(p.faint, 0.45);
    let corner = if p.is_neon() { p.primary } else { p.faint };
    for x in l..=r {
        cell(buf, x, t, '─', line);
        cell(buf, x, b, '─', line);
    }
    for y in t + 1..b {
        cell(buf, l, y, '│', line);
        cell(buf, r, y, '│', line);
    }
    cell(buf, l, t, '┌', corner);
    cell(buf, r, t, '┐', corner);
    cell(buf, l, b, '└', corner);
    cell(buf, r, b, '┘', corner);
    // bracket stubs make the corners read as HUD brackets
    cell(buf, l + 1, t, '─', corner);
    cell(buf, r - 1, t, '─', corner);
    cell(buf, l + 1, b, '─', corner);
    cell(buf, r - 1, b, '─', corner);
}

/// Selected-row highlight: a neon edge `▌` on the left and a background ramp
/// fading to the right. `strength` 0..=1 (eased), `edge` draws the bar.
pub fn selection(buf: &mut Buffer, area: Rect, strength: f32, edge: bool, th: &Theme) {
    if strength <= 0.02 || area.width == 0 {
        return;
    }
    let area = area.intersection(buf.area);
    // quantise the ramp so screenshots stay small and terminals don't repaint
    // every cell; one colour per run, painted with `set_style`
    let steps = 12u16.min(area.width).max(1);
    for k in 0..steps {
        let x0 = area.x + (area.width as u32 * k as u32 / steps as u32) as u16;
        let x1 = area.x + (area.width as u32 * (k as u32 + 1) / steps as u32) as u16;
        if x1 <= x0 {
            continue;
        }
        let bg = th.selection_ramp(strength, k as f32 / steps as f32);
        buf.set_style(Rect::new(x0, area.y, x1 - x0, area.height), Style::new().bg(bg.color()));
    }
    if edge && th.pal.is_neon() {
        let c = th.dim(th.accent, 0.35 + 0.65 * strength.clamp(0.0, 1.0));
        for y in area.top()..area.bottom() {
            cell(buf, area.x, y, '▌', c);
        }
    }
}

/// Progress bar: elapsed part is a primary → secondary ramp (neon) or the
/// accent (calm), the head glows with `level` (0..=1), `buffered` is dim,
/// the rest is the hairline track. Half-cell precision.
#[allow(clippy::too_many_arguments)]
pub fn progress(buf: &mut Buffer, x: u16, y: u16, w: u16, frac: f64, buffered: f32, level: f32, th: &Theme) {
    if w == 0 {
        return;
    }
    let p = &th.pal;
    let frac = frac.clamp(0.0, 1.0);
    let halves = (frac * w as f64 * 2.0).round() as u16;
    let buf_cells = (buffered.clamp(0.0, 1.0) * w as f32).round() as u16;
    let head = if halves == 0 { None } else { Some(((halves - 1) / 2).min(w - 1)) };
    let track = p.line;
    let buffered_c = p.line.mix(p.muted, 0.28);
    for i in 0..w {
        let Some(c) = buf.cell_mut((x + i, y)) else { continue };
        let filled = i * 2 + 2 <= halves;
        let half = i * 2 < halves && !filled;
        let t = if w > 1 { i as f32 / (w - 1) as f32 } else { 0.0 };
        let colour = if p.is_neon() { th.ramp(t) } else { th.accent };
        if Some(i) == head && frac > 0.0 && frac < 1.0 {
            // glowing head: pulses toward white with the audio level
            let glow = colour.mix(p.text, 0.25 + 0.6 * level.clamp(0.0, 1.0));
            c.set_char('●').set_fg(glow.color());
        } else if filled {
            c.set_char('━').set_fg(colour.color());
        } else if half {
            c.set_char('╸').set_fg(colour.color());
        } else if i < buf_cells {
            c.set_char('━').set_fg(buffered_c.color());
        } else {
            c.set_char('━').set_fg(track.color());
        }
    }
    // a soft glow on the two cells before the head
    if let Some(h) = head
        && p.is_neon()
    {
        for d in 1..=2u16 {
            if h >= d
                && let Some(c) = buf.cell_mut((x + h - d, y))
            {
                let t = if w > 1 { (h - d) as f32 / (w - 1) as f32 } else { 0.0 };
                let k = (0.35 / d as f32) * level.clamp(0.0, 1.0);
                c.set_fg(th.ramp(t).mix(p.text, k).color());
            }
        }
    }
}

/// Volume ramp `━━━━╸━━━` of `w` cells. Returns x after it.
pub fn volume(buf: &mut Buffer, x: u16, y: u16, w: u16, vol: f32, th: &Theme) -> u16 {
    let p = &th.pal;
    let halves = (vol.clamp(0.0, 1.0) * w as f32 * 2.0).round() as u16;
    for i in 0..w {
        let (ch, c) = if i * 2 + 2 <= halves {
            ('━', p.muted)
        } else if i * 2 < halves {
            ('╸', p.muted)
        } else {
            ('━', p.line)
        };
        cell(buf, x + i, y, ch, c);
    }
    x + w
}

pub const EIGHTHS: [char; 9] = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

/// Bar height in eighths for `level` 0..=1 over `rows` rows.
fn eighths(level: f32, rows: u16) -> u16 {
    (level.clamp(0.0, 1.0) * rows as f32 * 8.0).round() as u16
}

/// Resample `bands` to `n` columns (linear interpolation).
pub fn resample(bands: &[f32], n: usize) -> Vec<f32> {
    if bands.is_empty() || n == 0 {
        return vec![0.0; n];
    }
    (0..n)
        .map(|i| {
            let x = if n == 1 { 0.0 } else { i as f32 * (bands.len() - 1) as f32 / (n - 1) as f32 };
            let (a, f) = (x.floor() as usize, x.fract());
            let b = (a + 1).min(bands.len() - 1);
            bands[a] * (1.0 - f) + bands[b] * f
        })
        .collect()
}

/// Colour of a bar at `level`: neon runs primary → secondary with height,
/// calm brightens the accent.
fn bar_colour(th: &Theme, level: f32) -> Rgb {
    let lv = level.clamp(0.0, 1.0);
    if th.pal.is_neon() {
        th.dim(th.ramp((lv * 1.25 - 0.1).clamp(0.0, 1.0)), 0.55 + 0.45 * lv)
    } else {
        th.accent_dim(0.45 + 0.55 * lv)
    }
}

/// Spectrum visualizer in `area`. `peaks` (same length as `bands`, may be
/// empty) draws slowly falling peak caps.
pub fn visualizer(
    buf: &mut Buffer,
    area: Rect,
    bands: &[f32],
    peaks: &[f32],
    style: VisualizerStyle,
    th: &Theme,
    gap: bool,
) {
    if area.width == 0 || area.height == 0 || style == VisualizerStyle::Off {
        return;
    }
    // silence: draw nothing rather than a flat line
    if bands.iter().all(|b| *b < 0.01) {
        return;
    }
    let p = &th.pal;
    let step = if gap { 2 } else { 1 };
    let cols = (area.width as usize).div_ceil(step);
    let levels = resample(bands, cols);
    let caps = if peaks.len() == bands.len() { resample(peaks, cols) } else { Vec::new() };
    let rows = area.height;
    let cap_c = if p.is_neon() { p.secondary.mix(p.text, 0.25) } else { th.accent.mix(p.text, 0.3) };
    match style {
        VisualizerStyle::Bars | VisualizerStyle::Off => {
            for (ci, lv) in levels.iter().enumerate() {
                let x = area.x + (ci * step) as u16;
                if x >= area.right() {
                    break;
                }
                let h = eighths(*lv, rows).max(1);
                let col = bar_colour(th, *lv).color();
                for r in 0..rows {
                    let y = area.bottom() - 1 - r;
                    let fill = h.saturating_sub(r * 8).min(8);
                    if fill == 0 {
                        continue;
                    }
                    if let Some(c) = buf.cell_mut((x, y)) {
                        c.set_char(EIGHTHS[fill as usize]).set_fg(col);
                    }
                }
                // peak cap: a thin line one row above the peak, only when it hovers above the bar
                if let Some(pk) = caps.get(ci) {
                    let ph = eighths(*pk, rows);
                    if ph > h + 2 {
                        let r = (ph / 8).min(rows - 1);
                        let y = area.bottom() - 1 - r;
                        if let Some(c) = buf.cell_mut((x, y))
                            && c.symbol() == " "
                        {
                            c.set_char('▁').set_fg(cap_c.color());
                        }
                    }
                }
            }
        }
        VisualizerStyle::Mirror => {
            // grows from the middle row outward, upper half uses ▀-style tops
            let half = rows as f32 / 2.0;
            for (ci, lv) in levels.iter().enumerate() {
                let x = area.x + (ci * step) as u16;
                if x >= area.right() {
                    break;
                }
                let col = bar_colour(th, *lv).color();
                let ext = (lv.clamp(0.0, 1.0) * half * 2.0).round().max(1.0) as i32;
                let mid2 = rows as i32; // centre in half-row units
                for r in 0..rows {
                    let top2 = r as i32 * 2;
                    let up = top2 >= mid2 - ext && top2 < mid2 + ext;
                    let down = top2 + 1 >= mid2 - ext && top2 + 1 < mid2 + ext;
                    let ch = match (up, down) {
                        (true, true) => '█',
                        (true, false) => '▀',
                        (false, true) => '▄',
                        _ => continue,
                    };
                    if let Some(c) = buf.cell_mut((x, area.y + r)) {
                        c.set_char(ch).set_fg(col);
                    }
                }
                if let Some(pk) = caps.get(ci) {
                    let pext = (pk.clamp(0.0, 1.0) * half * 2.0).round() as i32;
                    if pext > ext + 1 {
                        let top = mid2 - pext;
                        let bot = mid2 + pext - 1;
                        for (half_row, ch) in [(top, '▄'), (bot, '▀')] {
                            let r = half_row.div_euclid(2);
                            if (0..rows as i32).contains(&r)
                                && let Some(c) = buf.cell_mut((x, area.y + r as u16))
                                && c.symbol() == " "
                            {
                                c.set_char(ch).set_fg(cap_c.color());
                            }
                        }
                    }
                }
            }
        }
        VisualizerStyle::Wave => {
            // braille line: 2×4 dots per cell
            let w_dots = area.width as usize * 2;
            let h_dots = rows as usize * 4;
            let lv = resample(bands, w_dots);
            let mut grid = vec![0u8; area.width as usize * rows as usize];
            let mut prev: Option<usize> = None;
            for (dx, l) in lv.iter().enumerate() {
                let yv = ((1.0 - l.clamp(0.0, 1.0)) * (h_dots - 1) as f32).round() as usize;
                let (lo, hi) = match prev {
                    Some(p) => (p.min(yv), p.max(yv)),
                    None => (yv, yv),
                };
                for dy in lo..=hi {
                    let (cx, cy) = (dx / 2, dy / 4);
                    let bit = braille_bit(dx % 2, dy % 4);
                    grid[cy * area.width as usize + cx] |= bit;
                }
                prev = Some(yv);
            }
            for r in 0..rows {
                let t = 1.0 - r as f32 / rows.max(1) as f32;
                let col = if p.is_neon() { th.ramp(t) } else { th.accent };
                for cx in 0..area.width {
                    let bits = grid[r as usize * area.width as usize + cx as usize];
                    if bits != 0
                        && let (Some(ch), Some(c)) =
                            (char::from_u32(0x2800 + bits as u32), buf.cell_mut((area.x + cx, area.y + r)))
                    {
                        c.set_char(ch).set_fg(col.color());
                    }
                }
            }
        }
    }
}

pub fn braille_bit(x: usize, y: usize) -> u8 {
    match (x, y) {
        (0, 0) => 0x01,
        (0, 1) => 0x02,
        (0, 2) => 0x04,
        (1, 0) => 0x08,
        (1, 1) => 0x10,
        (1, 2) => 0x20,
        (0, 3) => 0x40,
        _ => 0x80,
    }
}

/// Quiet braille spinner frame.
pub fn spinner(t: f64) -> &'static str {
    const F: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    F[((t * 12.0) as usize) % F.len()]
}

/// Skeleton row: faint blocks shaped like a real track row, with a scanline
/// sweep (`t` seconds) running left to right.
#[allow(clippy::too_many_arguments)]
pub fn skeleton_row(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    w: u16,
    cols: &[(u16, u16)],
    seed: usize,
    t: f64,
    th: &Theme,
) {
    let p = &th.pal;
    let sweep = if th.animations { ((t * 0.55).fract() as f32) * 1.4 - 0.2 } else { -1.0 };
    for (ci, (cx, cw)) in cols.iter().enumerate() {
        if *cw == 0 {
            continue;
        }
        // vary length per row/column so it reads as text
        let k = (seed * 7 + ci * 5) % 9;
        let len = ((*cw as usize) * (45 + k * 6) / 100).clamp(2, *cw as usize) as u16;
        for i in 0..len {
            let gx = x + cx + i;
            let pos = (gx.saturating_sub(x)) as f32 / w.max(1) as f32;
            let d = (pos - sweep).abs();
            let glow = (1.0 - d / 0.12).clamp(0.0, 1.0);
            let c = p.skeleton.mix(p.primary, 0.35 * glow * glow);
            cell(buf, gx, y, '▅', c);
        }
    }
}

/// Mini "now playing" equaliser, 3 cells wide, live from the spectrum.
pub fn mini_eq(buf: &mut Buffer, x: u16, y: u16, bands: &[f32], th: &Theme) {
    // three distinct regions of the spectrum, contrast-stretched so the bars dance
    let n = bands.len().max(1);
    let idx = [n / 16, n * 3 / 8, n * 3 / 4];
    let gain = [1.0, 1.6, 2.6];
    for i in 0..3 {
        let v = bands.get(idx[i]).copied().unwrap_or(0.0) * gain[i];
        let v = ((v - 0.15) / 0.7).clamp(0.0, 1.0);
        let h = ((v * 8.0).round() as usize).clamp(1, 8);
        let c = if th.pal.is_neon() { th.pal.ok.mix(th.accent, 0.35) } else { th.accent };
        cell(buf, x + i as u16, y, EIGHTHS[h], c);
    }
}

/// Paused marker in the index column: `▮▮`-free, text-safe `■`.
pub fn paused_mark(buf: &mut Buffer, x: u16, y: u16, th: &Theme) {
    cell(buf, x + 1, y, '■', th.accent);
}

/// Text with an RGB-split glitch: a cyan copy one cell left, a magenta copy
/// one cell right, the real text on top (missing a slice). `phase` 0..1
/// selects which slice is torn out.
pub fn glitch_text(buf: &mut Buffer, x: u16, y: u16, s: &str, style: Style, phase: f32, th: &Theme) {
    let p = &th.pal;
    let w = text::width(s) as u16;
    put(buf, x.saturating_sub(1), y, s, w, fg(th.dim(p.primary, 0.8)));
    put(buf, x + 1, y, s, w, fg(th.dim(p.secondary, 0.8)));
    put(buf, x, y, s, w, style);
    // tear one character out so the split shows through
    if w > 2 {
        let tear = x + ((phase.clamp(0.0, 0.999) * w as f32) as u16).min(w - 1);
        if let Some(c) = buf.cell_mut((tear, y)) {
            c.set_fg(p.secondary.color());
        }
    }
}

/// Draw a sprite from `glyphs` and return the x after it.
pub fn sprite(buf: &mut Buffer, x: u16, y: u16, sp: &crate::glyphs::Sprite, ink: Rgb) -> u16 {
    sp.draw(buf, x, y, ink)
}
