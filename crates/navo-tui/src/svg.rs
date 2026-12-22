//! Export a rendered [`Buffer`] as an SVG "screenshot" in a dark terminal
//! window. Block, box-drawing and braille glyphs are drawn as shapes so the
//! half-block cover art and bars are pixel exact in any font.

use crate::theme::Rgb;
use ratatui::buffer::{Buffer, Cell};
use ratatui::style::{Color, Modifier};
use std::fmt::Write;
use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone)]
pub struct SvgOptions {
    /// Cell size in px.
    pub cell_w: f32,
    pub cell_h: f32,
    pub font_size: f32,
    pub font_family: String,
    /// Window background (also used for `Color::Reset` backgrounds).
    pub background: Rgb,
    /// Colour for `Color::Reset` foregrounds.
    pub foreground: Rgb,
    /// Space between the window edge and the cell grid.
    pub padding: f32,
    /// Draw a title bar with three dots.
    pub title_bar: bool,
    pub title: Option<String>,
}

impl Default for SvgOptions {
    fn default() -> Self {
        Self {
            cell_w: 9.6,
            cell_h: 20.0,
            font_size: 16.0,
            font_family: "\"Cascadia Code\", \"JetBrains Mono\", Consolas, monospace".into(),
            background: crate::theme::BG_ASSUMED,
            foreground: crate::theme::FG,
            padding: 18.0,
            title_bar: true,
            title: Some("navo".into()),
        }
    }
}

impl SvgOptions {
    /// Window chrome that fits a pack: the original dark window for `neon`
    /// and `calm` (their screenshots stay byte-identical), the pack's own
    /// background for every other pack, so light packs get a light window.
    pub fn for_theme(kind: navo_core::config::UiTheme) -> Self {
        use navo_core::config::UiTheme;
        let pal = crate::theme::Palette::for_theme(kind);
        match kind {
            UiTheme::Neon | UiTheme::Calm => Self::default(),
            _ => Self { background: pal.bg_assumed, foreground: pal.text, ..Self::default() },
        }
    }
}

fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

fn resolve(c: Color, default: Rgb) -> Option<Rgb> {
    Some(match c {
        Color::Reset => return None,
        Color::Rgb(r, g, b) => Rgb(r, g, b),
        Color::Black => Rgb(0, 0, 0),
        Color::Red => Rgb(0xCD, 0x31, 0x31),
        Color::Green => Rgb(0x0D, 0xBC, 0x79),
        Color::Yellow => Rgb(0xE5, 0xE5, 0x10),
        Color::Blue => Rgb(0x24, 0x72, 0xC8),
        Color::Magenta => Rgb(0xBC, 0x3F, 0xBC),
        Color::Cyan => Rgb(0x11, 0xA8, 0xCD),
        Color::Gray => Rgb(0xCC, 0xCC, 0xCC),
        Color::DarkGray => Rgb(0x66, 0x66, 0x66),
        Color::White => Rgb(0xFF, 0xFF, 0xFF),
        Color::Indexed(i) => {
            let v = i;
            Rgb(v, v, v)
        }
        _ => default,
    })
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c => o.push(c),
        }
    }
    o
}

/// Is this symbol drawn as a shape?
fn is_graphic(sym: &str) -> bool {
    let mut it = sym.chars();
    let (Some(c), None) = (it.next(), it.next()) else { return false };
    matches!(
        c,
        '▀'..='▟'
            | '\u{1FB00}'..='\u{1FB3B}'
            | '━' | '─' | '│' | '┃' | '╸' | '╭' | '╮' | '╯' | '╰'
            | '┌' | '┐' | '└' | '┘' | '├' | '┤' | '┬' | '┴' | '┼'
            | '\u{2801}'..='\u{28FF}'
            | '●' | '■' | '▶' | '◀' | '⏸' | '⏮' | '⏭'
    )
}

struct Pen<'a> {
    out: &'a mut String,
    cw: f32,
    ch: f32,
}

impl Pen<'_> {
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb) {
        let _ = write!(
            self.out,
            r#"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="{}"/>"#,
            x,
            y,
            w,
            h,
            hex(c)
        );
    }

    /// Draw a graphic glyph in cell (col,row) with colour `c`.
    fn glyph(&mut self, col: u16, row: u16, sym: char, c: Rgb) {
        let (cw, ch) = (self.cw, self.ch);
        let x = col as f32 * cw;
        let y = row as f32 * ch;
        // slight overlap hides hairline seams between neighbouring cells
        let ov = 0.35;
        match sym {
            '▀' => self.rect(x, y, cw + ov, ch / 2.0 + ov, c),
            '▄' => self.rect(x, y + ch / 2.0, cw + ov, ch / 2.0 + ov, c),
            '█' => self.rect(x, y, cw + ov, ch + ov, c),
            '▁'..='▇' => {
                let n = (sym as u32 - '▁' as u32 + 1) as f32;
                let h = ch * n / 8.0;
                self.rect(x, y + ch - h, cw + ov, h + ov, c);
            }
            '▉'..='▏' => {
                let n = 8.0 - (sym as u32 - '▉' as u32) as f32 - 1.0;
                let w = (cw * n / 8.0).max(1.2);
                self.rect(x, y + 1.0, w, ch - 2.0, c);
            }
            '▐' => self.rect(x + cw / 2.0, y, cw / 2.0, ch + ov, c),
            '▔' => self.rect(x, y, cw + ov, ch / 8.0 + 0.3, c),
            '▕' => self.rect(x + cw * 7.0 / 8.0, y, cw / 8.0 + 0.3, ch + ov, c),
            '▖'..='▟' => {
                // quadrants: UL=1 UR=2 LL=4 LR=8
                let mask = match sym {
                    '▖' => 4,
                    '▗' => 8,
                    '▘' => 1,
                    '▙' => 13,
                    '▚' => 9,
                    '▛' => 7,
                    '▜' => 11,
                    '▝' => 2,
                    '▞' => 6,
                    _ => 14,
                };
                let (hw, hh) = (cw / 2.0, ch / 2.0);
                for (bit, (dx, dy)) in [(1, (0.0, 0.0)), (2, (hw, 0.0)), (4, (0.0, hh)), (8, (hw, hh))] {
                    if mask & bit != 0 {
                        self.rect(x + dx, y + dy, hw + ov, hh + ov, c);
                    }
                }
            }
            '\u{1FB00}'..='\u{1FB3B}' => {
                // legacy computing sextants: 2×3 pixels per cell
                let o = sym as u32 - 0x1FB00;
                let m = if o < 20 {
                    o + 1
                } else if o < 40 {
                    o + 2
                } else {
                    o + 3
                };
                let (pw, ph) = (cw / 2.0, ch / 3.0);
                for bit in 0..6u32 {
                    if m & (1 << bit) != 0 {
                        let (dx, dy) = ((bit % 2) as f32 * pw, (bit / 2) as f32 * ph);
                        self.rect(x + dx, y + dy, pw + ov, ph + ov, c);
                    }
                }
            }
            '┌' | '┐' | '└' | '┘' | '├' | '┤' | '┬' | '┴' | '┼' => {
                let (cx, cy) = (x + cw / 2.0, y + ch / 2.0);
                let (up, down, left, right) = match sym {
                    '┌' => (false, true, false, true),
                    '┐' => (false, true, true, false),
                    '└' => (true, false, false, true),
                    '┘' => (true, false, true, false),
                    '├' => (true, true, false, true),
                    '┤' => (true, true, true, false),
                    '┬' => (false, true, true, true),
                    '┴' => (true, false, true, true),
                    _ => (true, true, true, true),
                };
                if up {
                    self.rect(cx - 0.5, y, 1.0, ch / 2.0 + 0.5, c);
                }
                if down {
                    self.rect(cx - 0.5, cy - 0.5, 1.0, ch / 2.0 + 0.5 + ov, c);
                }
                if left {
                    self.rect(x, cy - 0.5, cw / 2.0 + 0.5, 1.0, c);
                }
                if right {
                    self.rect(cx - 0.5, cy - 0.5, cw / 2.0 + 0.5 + ov, 1.0, c);
                }
            }
            '■' => self.rect(x + cw * 0.15, y + ch * 0.32, cw * 0.7, ch * 0.36, c),
            '◀' => {
                let s = ch * 0.27;
                let (cx, cy) = (x + cw / 2.0, y + ch / 2.0);
                let _ = write!(
                    self.out,
                    r#"<path d="M{:.2},{:.2} L{:.2},{:.2} L{:.2},{:.2} Z" fill="{}" shape-rendering="geometricPrecision"/>"#,
                    cx + s * 0.75,
                    cy - s,
                    cx + s * 0.75 - s * 1.7,
                    cy,
                    cx + s * 0.75,
                    cy + s,
                    hex(c)
                );
            }
            '━' => self.rect(x, y + ch / 2.0 - 1.25, cw + ov, 2.5, c),
            '╸' => self.rect(x, y + ch / 2.0 - 1.25, cw / 2.0 + 0.6, 2.5, c),
            '─' => self.rect(x, y + ch / 2.0 - 0.5, cw + ov, 1.0, c),
            '│' => self.rect(x + cw / 2.0 - 0.5, y, 1.0, ch + ov, c),
            '┃' => self.rect(x + cw / 2.0 - 1.25, y, 2.5, ch + ov, c),
            '╭' | '╮' | '╯' | '╰' => {
                let (cx, cy) = (x + cw / 2.0, y + ch / 2.0);
                let r = cw / 2.0;
                let d = match sym {
                    '╭' => format!(
                        "M{:.2},{:.2} L{:.2},{:.2} A{r:.2},{r:.2} 0 0 1 {:.2},{:.2} L{:.2},{:.2}",
                        cx,
                        y + ch,
                        cx,
                        cy + r,
                        cx + r,
                        cy,
                        x + cw + ov,
                        cy
                    ),
                    '╮' => format!(
                        "M{:.2},{:.2} L{:.2},{:.2} A{r:.2},{r:.2} 0 0 1 {:.2},{:.2} L{:.2},{:.2}",
                        x,
                        cy,
                        cx - r,
                        cy,
                        cx,
                        cy + r,
                        cx,
                        y + ch
                    ),
                    '╯' => format!(
                        "M{:.2},{:.2} L{:.2},{:.2} A{r:.2},{r:.2} 0 0 1 {:.2},{:.2} L{:.2},{:.2}",
                        cx,
                        y,
                        cx,
                        cy - r,
                        cx - r,
                        cy,
                        x,
                        cy
                    ),
                    _ => format!(
                        "M{:.2},{:.2} L{:.2},{:.2} A{r:.2},{r:.2} 0 0 1 {:.2},{:.2} L{:.2},{:.2}",
                        x + cw + ov,
                        cy,
                        cx + r,
                        cy,
                        cx,
                        cy - r,
                        cx,
                        y
                    ),
                };
                let _ = write!(
                    self.out,
                    r#"<path d="{d}" fill="none" stroke="{}" stroke-width="1" shape-rendering="geometricPrecision"/>"#,
                    hex(c)
                );
            }
            '\u{2801}'..='\u{28FF}' => {
                let bits = sym as u32 - 0x2800;
                let r = (cw * 0.16).max(1.0);
                for (bit, (dx, dy)) in [
                    (0x01, (0, 0)),
                    (0x02, (0, 1)),
                    (0x04, (0, 2)),
                    (0x40, (0, 3)),
                    (0x08, (1, 0)),
                    (0x10, (1, 1)),
                    (0x20, (1, 2)),
                    (0x80, (1, 3)),
                ] {
                    if bits & bit != 0 {
                        let px = x + cw * (0.3 + 0.4 * dx as f32);
                        let py = y + ch * (0.14 + 0.24 * dy as f32);
                        let _ = write!(
                            self.out,
                            r#"<circle cx="{px:.2}" cy="{py:.2}" r="{r:.2}" fill="{}" shape-rendering="geometricPrecision"/>"#,
                            hex(c)
                        );
                    }
                }
            }
            '●' => {
                let _ = write!(
                    self.out,
                    r#"<circle cx="{:.2}" cy="{:.2}" r="{:.2}" fill="{}" shape-rendering="geometricPrecision"/>"#,
                    x + cw / 2.0,
                    y + ch / 2.0,
                    cw * 0.38,
                    hex(c)
                );
            }
            '▶' | '⏸' | '⏮' | '⏭' => {
                // media icons, ~11 px tall, centred in the cell
                let s = ch * 0.27;
                let (cx, cy) = (x + cw / 2.0, y + ch / 2.0);
                let tri = |out: &mut String, x0: f32, dir: f32, w: f32| {
                    let _ = write!(
                        out,
                        r#"<path d="M{:.2},{:.2} L{:.2},{:.2} L{:.2},{:.2} Z" fill="{}" shape-rendering="geometricPrecision"/>"#,
                        x0,
                        cy - s,
                        x0 + dir * w,
                        cy,
                        x0,
                        cy + s,
                        hex(c)
                    );
                };
                match sym {
                    '▶' => tri(&mut *self.out, cx - s * 0.75, 1.0, s * 1.7),
                    '⏸' => {
                        self.rect(cx - s * 0.75, cy - s, s * 0.55, s * 2.0, c);
                        self.rect(cx + s * 0.2, cy - s, s * 0.55, s * 2.0, c);
                    }
                    '⏮' => {
                        self.rect(cx - s * 1.05, cy - s, s * 0.35, s * 2.0, c);
                        tri(&mut *self.out, cx + s * 0.95, -1.0, s * 1.6);
                    }
                    _ => {
                        tri(&mut *self.out, cx - s * 0.95, 1.0, s * 1.6);
                        self.rect(cx + s * 0.7, cy - s, s * 0.35, s * 2.0, c);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Render the buffer as an SVG document.
pub fn buffer_to_svg(buf: &Buffer, opts: &SvgOptions) -> String {
    let area = buf.area;
    let (cw, ch) = (opts.cell_w, opts.cell_h);
    let title_h = if opts.title_bar { 34.0 } else { 0.0 };
    let gw = area.width as f32 * cw;
    let gh = area.height as f32 * ch;
    let w = gw + opts.padding * 2.0;
    let h = gh + opts.padding * 2.0 + title_h;
    let mut out = String::with_capacity(256 * 1024);
    let _ = write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w:.0}" height="{h:.0}" viewBox="0 0 {w:.2} {h:.2}">"#
    );
    let _ = write!(
        out,
        r#"<defs><clipPath id="win"><rect width="{w:.2}" height="{h:.2}" rx="11"/></clipPath></defs>"#
    );
    let _ = write!(
        out,
        r#"<g clip-path="url(#win)"><rect width="{w:.2}" height="{h:.2}" fill="{}"/>"#,
        hex(opts.background)
    );
    if opts.title_bar {
        // the bar is a shade off the window: lighter on a dark window, darker on a light one
        let light = crate::theme::luminance(opts.background) > 0.5;
        let toward = if light { Rgb(0, 0, 0) } else { Rgb(255, 255, 255) };
        let bar = opts.background.mix(toward, 0.025);
        let _ = write!(out, r#"<rect width="{w:.2}" height="{title_h:.2}" fill="{}"/>"#, hex(bar));
        let _ = write!(
            out,
            r#"<rect y="{:.2}" width="{w:.2}" height="1" fill="{}"/>"#,
            title_h - 1.0,
            hex(opts.background.mix(toward, 0.06))
        );
        let dots = if light { "#c9ccd4" } else { "#3a3e48" };
        for i in 0..3 {
            let _ = write!(
                out,
                r##"<circle cx="{:.1}" cy="{:.1}" r="6" fill="{dots}"/>"##,
                22.0 + i as f32 * 20.0,
                title_h / 2.0
            );
        }
        if let Some(t) = &opts.title {
            let title_fg = if light { "#8a8f99" } else { "#6b7180" };
            let _ = write!(
                out,
                r##"<text x="{:.2}" y="{:.2}" fill="{title_fg}" font-family='{}' font-size="13" text-anchor="middle">{}</text>"##,
                w / 2.0,
                title_h / 2.0 + 4.5,
                opts.font_family,
                esc(t)
            );
        }
    }
    let _ = write!(
        out,
        r#"<g transform="translate({:.2},{:.2})"><g shape-rendering="crispEdges">"#,
        opts.padding,
        opts.padding + title_h
    );

    // 1. backgrounds, merged per run
    let mut pen = Pen { out: &mut out, cw, ch };
    for row in 0..area.height {
        let mut run: Option<(u16, Rgb)> = None;
        for col in 0..=area.width {
            let bg = if col < area.width {
                buf.cell((area.x + col, area.y + row)).and_then(|c| resolve(c.bg, opts.background))
            } else {
                None
            };
            match (run, bg) {
                (Some((_, rc)), Some(b)) if rc == b => {}
                _ => {
                    if let Some((start, rc)) = run.take() {
                        pen.rect(
                            start as f32 * cw,
                            row as f32 * ch,
                            (col - start) as f32 * cw + 0.35,
                            ch + 0.35,
                            rc,
                        );
                    }
                    run = bg.map(|b| (col, b));
                }
            }
        }
    }

    // 2. graphic glyphs
    for row in 0..area.height {
        for col in 0..area.width {
            let Some(cell) = buf.cell((area.x + col, area.y + row)) else { continue };
            let sym = cell.symbol();
            if is_graphic(sym) {
                let c = resolve(cell.fg, opts.foreground).unwrap_or(opts.foreground);
                if let Some(chr) = sym.chars().next() {
                    pen.glyph(col, row, chr, c);
                }
            }
        }
    }

    out.push_str("</g>");

    // 3. text runs
    let _ = write!(
        out,
        r#"<g font-family='{}' font-size="{}" xml:space="preserve">"#,
        opts.font_family, opts.font_size
    );
    let baseline = ch * 0.5 + opts.font_size * 0.36;
    for row in 0..area.height {
        let mut col = 0u16;
        while col < area.width {
            let Some(cell) = buf.cell((area.x + col, area.y + row)) else { break };
            let sym = cell.symbol();
            if sym.trim().is_empty() || is_graphic(sym) {
                col += 1;
                continue;
            }
            // collect a run of same-style text (spaces are neutral)
            let key = style_key(cell, opts);
            let start = col;
            let mut text = String::new();
            let mut cells = 0u16;
            let mut pending_spaces = String::new();
            let mut pending_cells = 0u16;
            while col < area.width {
                let Some(c) = buf.cell((area.x + col, area.y + row)) else { break };
                let s = c.symbol();
                if is_graphic(s) {
                    break;
                }
                if s.trim().is_empty() {
                    pending_spaces.push(' ');
                    pending_cells += 1;
                    col += 1;
                    if pending_cells > 3 {
                        break;
                    }
                    continue;
                }
                if style_key(c, opts) != key {
                    break;
                }
                text.push_str(&pending_spaces);
                cells += pending_cells;
                pending_spaces.clear();
                pending_cells = 0;
                text.push_str(s);
                let sw = UnicodeWidthStr::width(s).max(1) as u16;
                cells += sw;
                col += sw;
            }
            let (fgc, b, i, dim) = key;
            let x = start as f32 * cw;
            let y = row as f32 * ch + baseline;
            let mut attrs = format!(r#" fill="{}""#, hex(fgc));
            if b {
                attrs.push_str(r#" font-weight="700""#);
            }
            if i {
                attrs.push_str(r#" font-style="italic""#);
            }
            if dim {
                attrs.push_str(r#" opacity="0.6""#);
            }
            let tl = cells as f32 * cw;
            let _ = write!(
                out,
                r#"<text x="{x:.2}" y="{y:.2}" textLength="{tl:.2}" lengthAdjust="spacing"{attrs}>{}</text>"#,
                esc(&text)
            );
        }
    }
    out.push_str("</g></g></g></svg>\n");
    out
}

fn style_key(c: &Cell, opts: &SvgOptions) -> (Rgb, bool, bool, bool) {
    (
        resolve(c.fg, opts.foreground).unwrap_or(opts.foreground),
        c.modifier.contains(Modifier::BOLD),
        c.modifier.contains(Modifier::ITALIC),
        c.modifier.contains(Modifier::DIM),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;
    use ratatui::style::Style;

    #[test]
    fn svg_has_window_text_and_blocks() {
        let mut b = Buffer::empty(Rect::new(0, 0, 20, 2));
        b.set_string(0, 0, "Привет & <ok>", Style::new().fg(Color::Rgb(1, 2, 3)));
        if let Some(c) = b.cell_mut((2, 1)) {
            c.set_char('▀').set_fg(Color::Rgb(255, 0, 0)).set_bg(Color::Rgb(0, 0, 255));
        }
        let svg = buffer_to_svg(&b, &SvgOptions::default());
        assert!(svg.starts_with("<svg"));
        assert!(svg.trim_end().ends_with("</svg>"));
        assert!(svg.contains("Привет &amp; &lt;ok"));
        assert!(svg.contains("#ff0000"), "upper half in fg");
        assert!(svg.contains("#0000ff"), "lower half in bg");
        assert!(svg.contains("#010203"));
        assert_eq!(svg.matches("<svg").count(), 1);
    }
}
