//! Pixel icons, brand marks and the wordmark, drawn with Unicode block
//! characters (half blocks, quadrants, sextants). Never emoji: Windows Terminal
//! draws emoji-presentation characters (⏮ ⏭ ⏸) as coloured tiles.
//!
//! Art is authored as small bitmaps and encoded into terminal cells:
//! - single-colour icons: `#` = ink, `.` = empty, encoded with sextants
//!   (2×3 pixels per cell, pixels close to square), see [`Sprite::ink`];
//! - multi-colour marks: one char per pixel looked up in a palette, encoded
//!   with half blocks (1×2 pixels per cell, square pixels), see [`Sprite::paint`].
//!
//! Empty pixels are transparent: drawing leaves those cells of the buffer as
//! they were, so sprites sit on any background.
//!
//! API contract (other modules depend on it): [`Glyph`], [`Size`], [`glyph`],
//! [`brand`], [`wordmark`], [`Sprite::draw`], [`Sprite::w`], [`Sprite::h`].

use crate::theme::Rgb;
use navo_core::ProviderKind;
use ratatui::buffer::Buffer;
use ratatui::style::Color;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Every icon the UI uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Glyph {
    Prev,
    Play,
    Pause,
    Next,
    Shuffle,
    Repeat,
    RepeatOne,
    Heart,
    HeartOutline,
    Search,
    Volume,
    VolumeMute,
    Wave,
    Playlist,
    Queue,
    Lyrics,
    Explicit,
    Lossless,
}

impl Glyph {
    pub const ALL: [Glyph; 18] = [
        Glyph::Prev,
        Glyph::Play,
        Glyph::Pause,
        Glyph::Next,
        Glyph::Shuffle,
        Glyph::Repeat,
        Glyph::RepeatOne,
        Glyph::Heart,
        Glyph::HeartOutline,
        Glyph::Search,
        Glyph::Volume,
        Glyph::VolumeMute,
        Glyph::Wave,
        Glyph::Playlist,
        Glyph::Queue,
        Glyph::Lyrics,
        Glyph::Explicit,
        Glyph::Lossless,
    ];
}

/// Sprite sizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Size {
    /// One text row, 1–2 columns: inline next to text.
    Small,
    /// Two rows, 3–4 columns: transport controls in the player bar.
    Large,
}

/// One terminal cell of a sprite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub symbol: String,
    /// `None`: use the ink colour passed to [`Sprite::draw`].
    pub fg: Option<Rgb>,
    /// `None`: keep the buffer's background.
    pub bg: Option<Rgb>,
}

/// A block of cells; `None` cells are transparent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sprite {
    w: u16,
    h: u16,
    cells: Vec<Option<Cell>>,
}

impl Sprite {
    /// Width in columns.
    pub fn w(&self) -> u16 {
        self.w
    }
    /// Height in rows.
    pub fn h(&self) -> u16 {
        self.h
    }
    pub fn cell(&self, col: u16, row: u16) -> Option<&Cell> {
        self.cells.get(row as usize * self.w as usize + col as usize).and_then(Option::as_ref)
    }

    /// Single-colour art: `#` (or any char other than `.` and space) = ink.
    /// Encoded with sextants: every 2×3 pixels become one cell. Rows are
    /// padded to a multiple of 3, columns to a multiple of 2.
    pub fn ink(rows: &[&str]) -> Self {
        let ph = rows.len();
        let pw = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0);
        let on = |x: usize, y: usize| -> bool {
            rows.get(y).and_then(|r| r.chars().nth(x)).is_some_and(|c| c != '.' && c != ' ')
        };
        let w = pw.div_ceil(2);
        let h = ph.div_ceil(3);
        let mut cells = Vec::with_capacity(w * h);
        for cy in 0..h {
            for cx in 0..w {
                let mut mask = 0u8;
                for (bit, (dx, dy)) in
                    [(0, 0), (1, 0), (0, 1), (1, 1), (0, 2), (1, 2)].into_iter().enumerate()
                {
                    if on(cx * 2 + dx, cy * 3 + dy) {
                        mask |= 1 << bit;
                    }
                }
                cells.push(sextant(mask).map(|s| Cell { symbol: s.to_string(), fg: None, bg: None }));
            }
        }
        Self { w: w as u16, h: h as u16, cells }
    }

    /// Multi-colour art: one char per pixel, looked up in `palette`; chars not
    /// in the palette (`.`, space) are transparent. Encoded with half blocks:
    /// every 1×2 pixels become one cell. Rows are padded to an even count.
    pub fn paint(rows: &[&str], palette: &[(char, Rgb)]) -> Self {
        let ph = rows.len();
        let pw = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0);
        let px = |x: usize, y: usize| -> Option<Rgb> {
            let c = rows.get(y).and_then(|r| r.chars().nth(x))?;
            palette.iter().find(|(k, _)| *k == c).map(|(_, v)| *v)
        };
        let h = ph.div_ceil(2);
        let mut cells = Vec::with_capacity(pw * h);
        for cy in 0..h {
            for cx in 0..pw {
                let cell = match (px(cx, cy * 2), px(cx, cy * 2 + 1)) {
                    (None, None) => None,
                    (Some(t), None) => Some(Cell { symbol: "▀".into(), fg: Some(t), bg: None }),
                    (None, Some(b)) => Some(Cell { symbol: "▄".into(), fg: Some(b), bg: None }),
                    (Some(t), Some(b)) if t == b => {
                        Some(Cell { symbol: "█".into(), fg: Some(t), bg: None })
                    }
                    (Some(t), Some(b)) => Some(Cell { symbol: "▀".into(), fg: Some(t), bg: Some(b) }),
                };
                cells.push(cell);
            }
        }
        Self { w: pw as u16, h: h as u16, cells }
    }

    /// Draw at (`x`, `y`) with `ink` for cells without their own colour.
    /// Clipped to the buffer. Returns the x just right of the sprite.
    pub fn draw(&self, buf: &mut Buffer, x: u16, y: u16, ink: Rgb) -> u16 {
        let area = buf.area;
        for row in 0..self.h {
            for col in 0..self.w {
                let Some(c) = self.cell(col, row) else { continue };
                let (cx, cy) = (x.saturating_add(col), y.saturating_add(row));
                if cx >= area.right() || cy >= area.bottom() || cx < area.x || cy < area.y {
                    continue;
                }
                let fg = c.fg.unwrap_or(ink);
                let cell = &mut buf[(cx, cy)];
                cell.set_symbol(&c.symbol);
                cell.set_fg(Color::Rgb(fg.0, fg.1, fg.2));
                if let Some(bg) = c.bg {
                    cell.set_bg(Color::Rgb(bg.0, bg.1, bg.2));
                }
            }
        }
        x.saturating_add(self.w)
    }
}

/// The character for a 2×3 pixel mask (bit 0 = top left, 1 = top right,
/// 2 = middle left … 5 = bottom right). `None` for an empty mask.
pub fn sextant(mask: u8) -> Option<char> {
    let m = (mask & 0x3F) as u32;
    match m {
        0 => None,
        63 => Some('█'),
        21 => Some('▌'),
        42 => Some('▐'),
        _ => char::from_u32(0x1FB00 + m - 1 - u32::from(m > 21) - u32::from(m > 42)),
    }
}

// ---------------------------------------------------------------- art
//
// Placeholder art. The final set replaces these bitmaps; keep sizes:
// Large = 6×6 px (3×2 cells) or 8×6 px (4×2 cells); Small = up to 4×3 px (2×1 cells).

fn art(g: Glyph, size: Size) -> Sprite {
    use Glyph::*;
    match (g, size) {
        (Play, Size::Large) => Sprite::ink(&["##....", "####..", "######", "######", "####..", "##...."]),
        (Pause, Size::Large) => Sprite::ink(&["##..##", "##..##", "##..##", "##..##", "##..##", "##..##"]),
        (Prev, Size::Large) => Sprite::ink(&["#...##", "#.####", "######", "######", "#.####", "#...##"]),
        (Next, Size::Large) => Sprite::ink(&["##...#", "####.#", "######", "######", "####.#", "##...#"]),
        (Play, Size::Small) => Sprite::ink(&["#...", "###.", "#..."]),
        (Pause, Size::Small) => Sprite::ink(&["#.#.", "#.#.", "#.#."]),
        (Prev, Size::Small) => Sprite::ink(&["#..#", "#.##", "#..#"]),
        (Next, Size::Small) => Sprite::ink(&["#..#", "##.#", "#..#"]),
        (_, Size::Large) => Sprite::ink(&["######", "#....#", "#....#", "#....#", "#....#", "######"]),
        (_, Size::Small) => Sprite::ink(&["####", "#..#", "####"]),
    }
}

fn brand_art(kind: ProviderKind, size: Size) -> Sprite {
    let [r, g, b] = kind.brand_rgb();
    let c = Rgb(r, g, b);
    match size {
        Size::Small => Sprite::paint(&[".cc.", "cccc"], &[('c', c)]),
        Size::Large => Sprite::paint(
            &["..cccc..", ".cccccc.", "cccccccc", "cccccccc", ".cccccc.", "..cccc.."],
            &[('c', c)],
        ),
    }
}

fn wordmark_art() -> Sprite {
    Sprite::ink(&[
        "#...#..###..#...#..###.",
        "##..#.#...#.#...#.#...#",
        "#.#.#.#####.#...#.#...#",
        "#..##.#...#..#.#..#...#",
        "#...#.#...#...#....###.",
        ".......................",
    ])
}

// ---------------------------------------------------------------- lookup

type Cache<K> = OnceLock<HashMap<K, Sprite>>;

/// The sprite for an icon.
pub fn glyph(g: Glyph, size: Size) -> &'static Sprite {
    static CACHE: Cache<(Glyph, Size)> = OnceLock::new();
    let map = CACHE.get_or_init(|| {
        let mut m = HashMap::new();
        for g in Glyph::ALL {
            for s in [Size::Small, Size::Large] {
                m.insert((g, s), art(g, s));
            }
        }
        m
    });
    &map[&(g, size)]
}

/// The mark of a music service, in its own colours.
pub fn brand(kind: ProviderKind, size: Size) -> &'static Sprite {
    static CACHE: Cache<(ProviderKind, Size)> = OnceLock::new();
    let map = CACHE.get_or_init(|| {
        let mut m = HashMap::new();
        for k in [ProviderKind::Yandex, ProviderKind::Spotify, ProviderKind::Demo] {
            for s in [Size::Small, Size::Large] {
                m.insert((k, s), brand_art(k, s));
            }
        }
        m
    });
    &map[&(kind, size)]
}

/// The "navo" wordmark (single colour), for the splash and the wide header.
pub fn wordmark() -> &'static Sprite {
    static CACHE: OnceLock<Sprite> = OnceLock::new();
    CACHE.get_or_init(wordmark_art)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sextant_table() {
        assert_eq!(sextant(0), None);
        assert_eq!(sextant(1), Some('\u{1FB00}'));
        assert_eq!(sextant(20), Some('\u{1FB13}'));
        assert_eq!(sextant(21), Some('▌'));
        assert_eq!(sextant(22), Some('\u{1FB14}'));
        assert_eq!(sextant(42), Some('▐'));
        assert_eq!(sextant(43), Some('\u{1FB28}'));
        assert_eq!(sextant(62), Some('\u{1FB3B}'));
        assert_eq!(sextant(63), Some('█'));
    }

    #[test]
    fn sizes_and_no_emoji() {
        for g in Glyph::ALL {
            let s = glyph(g, Size::Small);
            assert_eq!(s.h(), 1, "{g:?} small must be one row");
            assert!(s.w() <= 2, "{g:?} small must be at most 2 columns");
            let l = glyph(g, Size::Large);
            assert_eq!(l.h(), 2, "{g:?} large must be two rows");
            assert!((3..=4).contains(&l.w()), "{g:?} large must be 3–4 columns");
        }
        for k in [ProviderKind::Yandex, ProviderKind::Spotify, ProviderKind::Demo] {
            assert_eq!(brand(k, Size::Small).h(), 1);
        }
        let all = Glyph::ALL
            .iter()
            .flat_map(|g| [glyph(*g, Size::Small), glyph(*g, Size::Large)])
            .chain([wordmark()])
            .flat_map(|s| s.cells.iter().flatten().map(|c| c.symbol.clone()).collect::<Vec<_>>());
        for sym in all {
            for ch in sym.chars() {
                let cp = ch as u32;
                let ok = (0x2580..=0x259F).contains(&cp)
                    || (0x1FB00..=0x1FBFF).contains(&cp)
                    || (0x2500..=0x257F).contains(&cp);
                assert!(ok, "unexpected char {ch:?} (U+{cp:04X}) in a sprite");
            }
        }
    }
}
