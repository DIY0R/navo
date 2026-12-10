//! Drawing primitives shared by all screens.

use crate::text;
use crate::theme::{self, Rgb, Theme};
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
    if y >= area.bottom() || x >= area.right() || max == 0 {
        return x;
    }
    let max = max.min(area.right() - x);
    let t = text::truncate(s, max as usize);
    buf.set_stringn(x, y, &t, max as usize, style).0
}

/// Right-aligned text ending at `right` (exclusive).
pub fn put_right(buf: &mut Buffer, right: u16, y: u16, s: &str, style: Style) -> u16 {
    let w = text::width(s) as u16;
    let x = right.saturating_sub(w);
    put(buf, x, y, s, w, style);
    x
}

/// Centred text in `area` row `y`.
pub fn put_center(buf: &mut Buffer, area: Rect, y: u16, s: &str, style: Style) {
    let w = (text::width(s) as u16).min(area.width);
    let x = area.x + (area.width - w) / 2;
    put(buf, x, y, s, w, style);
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
    parts.iter().map(|(s, _)| text::width(s) as u16).sum()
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

/// Set the background of a row segment without touching the text.
pub fn tint(buf: &mut Buffer, area: Rect, bg: Rgb) {
    let area = area.intersection(buf.area);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            if let Some(c) = buf.cell_mut((x, y)) {
                c.set_bg(bg.color());
            }
        }
    }
}

/// Horizontal hairline.
pub fn hline(buf: &mut Buffer, x: u16, y: u16, w: u16) {
    for i in 0..w {
        if let Some(c) = buf.cell_mut((x + i, y)) {
            c.set_char('─').set_fg(theme::LINE.color());
        }
    }
}

/// Floating overlay card: rounded hairline border, solid background.
pub fn card(buf: &mut Buffer, area: Rect, th: &Theme) {
    let bg = th.bg_rgb().mix(theme::FG, 0.035);
    fill(buf, area, bg.color());
    let border = fg(theme::LINE.mix(theme::FAINT, 0.35)).bg(bg.color());
    let (l, r, t, b) = (area.left(), area.right() - 1, area.top(), area.bottom() - 1);
    for x in l..=r {
        let ch_t = if x == l {
            "╭"
        } else if x == r {
            "╮"
        } else {
            "─"
        };
        let ch_b = if x == l {
            "╰"
        } else if x == r {
            "╯"
        } else {
            "─"
        };
        buf.set_string(x, t, ch_t, border);
        buf.set_string(x, b, ch_b, border);
    }
    for y in t + 1..b {
        buf.set_string(l, y, "│", border);
        buf.set_string(r, y, "│", border);
    }
}

/// Thin progress bar. `frac` in 0..=1. Accent fill, hairline track, half-cell precision.
pub fn progress(buf: &mut Buffer, x: u16, y: u16, w: u16, frac: f64, th: &Theme) {
    if w == 0 {
        return;
    }
    let frac = frac.clamp(0.0, 1.0);
    let halves = (frac * w as f64 * 2.0).round() as u16;
    let acc = th.accent.color();
    for i in 0..w {
        let Some(c) = buf.cell_mut((x + i, y)) else { continue };
        let filled = i * 2 + 2 <= halves;
        let half = i * 2 < halves && !filled;
        if filled {
            c.set_char('━').set_fg(acc);
        } else if half {
            c.set_char('╸').set_fg(acc);
        } else {
            c.set_char('━').set_fg(theme::LINE.color());
        }
    }
}

const EIGHTHS: [char; 9] = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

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

/// Spectrum visualizer in `area`, accent coloured; taller bars are brighter.
pub fn visualizer(
    buf: &mut Buffer,
    area: Rect,
    bands: &[f32],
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
    let step = if gap { 2 } else { 1 };
    let cols = (area.width as usize).div_ceil(step);
    let levels = resample(bands, cols);
    let rows = area.height;
    match style {
        VisualizerStyle::Bars | VisualizerStyle::Off => {
            for (ci, lv) in levels.iter().enumerate() {
                let x = area.x + (ci * step) as u16;
                if x >= area.right() {
                    break;
                }
                let h = eighths(*lv, rows).max(1);
                let col = th.accent_dim(0.45 + 0.55 * lv.clamp(0.0, 1.0)).color();
                for r in 0..rows {
                    let from_bottom = r;
                    let y = area.bottom() - 1 - r;
                    let fill = h.saturating_sub(from_bottom * 8).min(8);
                    if fill == 0 {
                        continue;
                    }
                    if let Some(c) = buf.cell_mut((x, y)) {
                        c.set_char(EIGHTHS[fill as usize]).set_fg(col);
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
                let col = th.accent_dim(0.45 + 0.55 * lv.clamp(0.0, 1.0)).color();
                // extent in half-rows from the centre line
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
            let col = th.accent.color();
            for r in 0..rows {
                for cx in 0..area.width {
                    let bits = grid[r as usize * area.width as usize + cx as usize];
                    if bits != 0
                        && let (Some(ch), Some(c)) =
                            (char::from_u32(0x2800 + bits as u32), buf.cell_mut((area.x + cx, area.y + r)))
                    {
                        c.set_char(ch).set_fg(col);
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

/// Skeleton row: faint blocks shaped like a real track row.
pub fn skeleton_row(buf: &mut Buffer, x: u16, y: u16, cols: &[(u16, u16)], seed: usize) {
    let st = fg(theme::SKELETON);
    for (ci, (cx, cw)) in cols.iter().enumerate() {
        if *cw == 0 {
            continue;
        }
        // vary length per row/column so it reads as text
        let k = (seed * 7 + ci * 5) % 9;
        let len = ((*cw as usize) * (45 + k * 6) / 100).clamp(2, *cw as usize) as u16;
        let s: String = std::iter::repeat_n('▅', len as usize).collect();
        put(buf, x + cx, y, &s, *cw, st);
    }
}

/// Mini "now playing" equaliser, 3 cells wide.
pub fn mini_eq(buf: &mut Buffer, x: u16, y: u16, bands: &[f32], th: &Theme) {
    // three distinct regions of the spectrum, contrast-stretched so the bars dance
    let n = bands.len().max(1);
    let idx = [n / 16, n * 3 / 8, n * 3 / 4];
    let gain = [1.0, 1.6, 2.6];
    for i in 0..3 {
        let v = bands.get(idx[i]).copied().unwrap_or(0.0) * gain[i];
        let v = ((v - 0.15) / 0.7).clamp(0.0, 1.0);
        let h = ((v * 8.0).round() as usize).clamp(1, 8);
        if let Some(c) = buf.cell_mut((x + i as u16, y)) {
            c.set_char(EIGHTHS[h]).set_fg(th.accent.color());
        }
    }
}
