//! A 5×7 pixel block font (Latin, digits, Cyrillic) rendered either with
//! half blocks (4 rows per line) or sextants (3 rows per line). Used for the
//! login code and the big title on the "now playing" screen.

use ratatui::buffer::Buffer;
use ratatui::style::Color;

/// Glyph height in terminal rows (half-block rendering).
pub const ROWS: u16 = 4;
/// Glyph height in terminal rows (sextant rendering).
pub const ROWS_SMALL: u16 = 3;
const W: usize = 5;
/// Pixel gap between glyphs.
const GAP: usize = 1;
/// Width of a space in pixels.
const SPACE: usize = 4;

fn glyph(c: char) -> Option<[&'static str; 7]> {
    let c = c.to_uppercase().next().unwrap_or(c);
    Some(match c {
        '0' => [".###.", "#...#", "#..##", "#.#.#", "##..#", "#...#", ".###."],
        '1' => ["..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###."],
        '2' => [".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####"],
        '3' => ["####.", "....#", "....#", ".###.", "....#", "....#", "####."],
        '4' => ["...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#."],
        '5' => ["#####", "#....", "####.", "....#", "....#", "#...#", ".###."],
        '6' => ["..##.", ".#...", "#....", "####.", "#...#", "#...#", ".###."],
        '7' => ["#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#..."],
        '8' => [".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###."],
        '9' => [".###.", "#...#", "#...#", ".####", "....#", "...#.", ".##.."],
        'A' | 'А' => [".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
        'B' | 'В' => ["####.", "#...#", "#...#", "####.", "#...#", "#...#", "####."],
        'C' | 'С' => [".###.", "#...#", "#....", "#....", "#....", "#...#", ".###."],
        'D' => ["###..", "#..#.", "#...#", "#...#", "#...#", "#..#.", "###.."],
        'E' | 'Е' => ["#####", "#....", "#....", "####.", "#....", "#....", "#####"],
        'F' => ["#####", "#....", "#....", "####.", "#....", "#....", "#...."],
        'G' => [".###.", "#...#", "#....", "#.###", "#...#", "#...#", ".####"],
        'H' | 'Н' => ["#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
        'I' => [".###.", "..#..", "..#..", "..#..", "..#..", "..#..", ".###."],
        'J' => ["..###", "...#.", "...#.", "...#.", "...#.", "#..#.", ".##.."],
        'K' | 'К' => ["#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#"],
        'L' => ["#....", "#....", "#....", "#....", "#....", "#....", "#####"],
        'M' | 'М' => ["#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#"],
        'N' => ["#...#", "#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#"],
        'O' | 'О' => [".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
        'P' | 'Р' => ["####.", "#...#", "#...#", "####.", "#....", "#....", "#...."],
        'Q' => [".###.", "#...#", "#...#", "#...#", "#.#.#", "#..#.", ".##.#"],
        'R' => ["####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#"],
        'S' => [".####", "#....", "#....", ".###.", "....#", "....#", "####."],
        'T' | 'Т' => ["#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#.."],
        'U' => ["#...#", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
        'V' => ["#...#", "#...#", "#...#", "#...#", "#...#", ".#.#.", "..#.."],
        'W' => ["#...#", "#...#", "#...#", "#.#.#", "#.#.#", "#.#.#", ".#.#."],
        'X' | 'Х' => ["#...#", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", "#...#"],
        'Y' => ["#...#", "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#.."],
        'Z' => ["#####", "....#", "...#.", "..#..", ".#...", "#....", "#####"],
        'Б' => ["#####", "#....", "#....", "####.", "#...#", "#...#", "####."],
        'Г' => ["#####", "#....", "#....", "#....", "#....", "#....", "#...."],
        'Д' => ["..##.", ".#.#.", ".#.#.", ".#.#.", ".#.#.", "#####", "#...#"],
        'Ё' => [".#.#.", "#####", "#....", "####.", "#....", "#....", "#####"],
        'Ж' => ["#.#.#", "#.#.#", ".###.", "..#..", ".###.", "#.#.#", "#.#.#"],
        'З' => ["####.", "....#", "....#", ".###.", "....#", "....#", "####."],
        'И' => ["#...#", "#...#", "#..##", "#.#.#", "##..#", "#...#", "#...#"],
        'Й' => [".#.#.", "..#..", "#...#", "#..##", "#.#.#", "##..#", "#...#"],
        'Л' => ["..###", ".#..#", ".#..#", ".#..#", ".#..#", ".#..#", "#...#"],
        'П' => ["#####", "#...#", "#...#", "#...#", "#...#", "#...#", "#...#"],
        'У' => ["#...#", "#...#", "#...#", ".####", "....#", "#...#", ".###."],
        'Ф' => ["..#..", ".###.", "#.#.#", "#.#.#", ".###.", "..#..", "..#.."],
        'Ц' => ["#..#.", "#..#.", "#..#.", "#..#.", "#..#.", "#####", "....#"],
        'Ч' => ["#...#", "#...#", "#...#", ".####", "....#", "....#", "....#"],
        'Ш' => ["#.#.#", "#.#.#", "#.#.#", "#.#.#", "#.#.#", "#.#.#", "#####"],
        'Щ' => ["#.#.#", "#.#.#", "#.#.#", "#.#.#", "#.#.#", "#####", "....#"],
        'Ъ' => ["##...", ".#...", ".#...", ".###.", ".#..#", ".#..#", ".###."],
        'Ы' => ["#...#", "#...#", "#...#", "##..#", "#.#.#", "#.#.#", "##..#"],
        'Ь' => ["#....", "#....", "#....", "####.", "#...#", "#...#", "####."],
        'Э' => ["####.", "....#", "....#", ".####", "....#", "....#", "####."],
        'Ю' => ["#..#.", "#.#.#", "#.#.#", "###.#", "#.#.#", "#.#.#", "#..#."],
        'Я' => [".####", "#...#", "#...#", ".####", "..#.#", ".#..#", "#...#"],
        '-' | '—' | '–' => [".....", ".....", ".....", ".###.", ".....", ".....", "....."],
        '.' => [".....", ".....", ".....", ".....", ".....", "..##.", "..##."],
        ',' => [".....", ".....", ".....", ".....", "..##.", "..##.", ".#..."],
        '!' => ["..#..", "..#..", "..#..", "..#..", "..#..", ".....", "..#.."],
        '?' => [".###.", "#...#", "....#", "...#.", "..#..", ".....", "..#.."],
        '\'' | '’' => ["..#..", "..#..", ".#...", ".....", ".....", ".....", "....."],
        ':' => [".....", "..##.", "..##.", ".....", "..##.", "..##.", "....."],
        '&' => [".##..", "#..#.", ".##..", ".##.#", "#..#.", "#..#.", ".##.#"],
        '(' => ["...#.", "..#..", ".#...", ".#...", ".#...", "..#..", "...#."],
        ')' => [".#...", "..#..", "...#.", "...#.", "...#.", "..#..", ".#..."],
        _ => return None,
    })
}

/// Lowercase Latin glyphs, used where case matters (the login code: Yandex
/// device codes are lowercase and the sign-in page is case-sensitive).
fn lower(c: char) -> Option<[&'static str; 7]> {
    Some(match c {
        'a' => [".....", ".....", ".###.", "....#", ".####", "#...#", ".####"],
        'b' => ["#....", "#....", "####.", "#...#", "#...#", "#...#", "####."],
        'c' => [".....", ".....", ".###.", "#....", "#....", "#...#", ".###."],
        'd' => ["....#", "....#", ".####", "#...#", "#...#", "#...#", ".####"],
        'e' => [".....", ".....", ".###.", "#...#", "#####", "#....", ".###."],
        'f' => ["..##.", ".#..#", ".#...", "###..", ".#...", ".#...", ".#..."],
        'g' => [".....", ".....", ".####", "#...#", ".####", "....#", ".###."],
        'h' => ["#....", "#....", "####.", "#...#", "#...#", "#...#", "#...#"],
        'i' => ["..#..", ".....", ".##..", "..#..", "..#..", "..#..", ".###."],
        'j' => ["...#.", ".....", "..##.", "...#.", "...#.", "#..#.", ".##.."],
        'k' => ["#....", "#....", "#..#.", "#.#..", "##...", "#.#..", "#..#."],
        'l' => ["##...", ".#...", ".#...", ".#...", ".#...", ".#...", "..##."],
        'm' => [".....", ".....", "##.#.", "#.#.#", "#.#.#", "#.#.#", "#.#.#"],
        'n' => [".....", ".....", "####.", "#...#", "#...#", "#...#", "#...#"],
        'o' => [".....", ".....", ".###.", "#...#", "#...#", "#...#", ".###."],
        'p' => [".....", "####.", "#...#", "#...#", "####.", "#....", "#...."],
        'q' => [".....", ".....", ".####", "#...#", ".####", "....#", "....#"],
        'r' => [".....", ".....", "#.##.", "##..#", "#....", "#....", "#...."],
        's' => [".....", ".....", ".####", "#....", ".###.", "....#", "####."],
        't' => [".#...", ".#...", "###..", ".#...", ".#...", ".#..#", "..##."],
        'u' => [".....", ".....", "#...#", "#...#", "#...#", "#..##", ".##.#"],
        'v' => [".....", ".....", "#...#", "#...#", "#...#", ".#.#.", "..#.."],
        'w' => [".....", ".....", "#...#", "#...#", "#.#.#", "#.#.#", ".#.#."],
        'x' => [".....", ".....", "#...#", ".#.#.", "..#..", ".#.#.", "#...#"],
        'y' => [".....", "#...#", "#...#", "#...#", ".####", "....#", ".###."],
        'z' => [".....", ".....", "#####", "...#.", "..#..", ".#...", "#####"],
        _ => return None,
    })
}

/// Can every character of `s` be drawn?
pub fn supported(s: &str) -> bool {
    s.chars().all(|c| c == ' ' || glyph(c).is_some())
}

/// Width in pixels of `s`.
fn px_width(s: &str) -> usize {
    let mut w = 0;
    for (i, c) in s.chars().enumerate() {
        if i > 0 {
            w += GAP;
        }
        w += if c == ' ' { SPACE } else { W };
    }
    // keep glyph starts on even pixels for the sextant renderer
    w + (w % 2)
}

/// Width in cells of `s` in the big font (half-block rendering: 1 cell per pixel).
pub fn width(s: &str) -> u16 {
    px_width(s) as u16
}

/// Width in cells of `s` in the small (sextant) rendering: 2 pixels per cell.
pub fn width_small(s: &str) -> u16 {
    px_width(s).div_ceil(2) as u16
}

/// Rasterise `s` into a 7-row pixel grid.
fn raster(s: &str, exact: bool) -> (usize, Vec<bool>) {
    let w = px_width(s).max(1);
    let mut px = vec![false; w * 7];
    let mut x = 0usize;
    for (i, c) in s.chars().enumerate() {
        if i > 0 {
            x += GAP;
        }
        if c == ' ' {
            x += SPACE;
            continue;
        }
        let g = if exact && c.is_ascii_lowercase() { lower(c) } else { glyph(c) };
        if let Some(g) = g {
            for (row, line) in g.iter().enumerate() {
                for (col, b) in line.bytes().enumerate() {
                    if b == b'#' && x + col < w {
                        px[row * w + x + col] = true;
                    }
                }
            }
        }
        x += W;
    }
    (w, px)
}

/// Draw `s` with half blocks, top-left at (x, y). Uses [`ROWS`] rows.
/// Letters are drawn as capitals.
pub fn draw(buf: &mut Buffer, x: u16, y: u16, s: &str, color: Color) {
    draw_half(buf, x, y, s, color, false);
}

/// Like [`draw`], but keeps the case of Latin letters, for text the user has
/// to type exactly (a sign-in code).
pub fn draw_exact(buf: &mut Buffer, x: u16, y: u16, s: &str, color: Color) {
    draw_half(buf, x, y, s, color, true);
}

fn draw_half(buf: &mut Buffer, x: u16, y: u16, s: &str, color: Color, exact: bool) {
    let (w, px) = raster(s, exact);
    let at = |cx: usize, cy: usize| cy < 7 && cx < w && px[cy * w + cx];
    for row in 0..ROWS as usize {
        for col in 0..w {
            let sym = match (at(col, row * 2), at(col, row * 2 + 1)) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                _ => continue,
            };
            if let Some(c) = buf.cell_mut((x + col as u16, y + row as u16)) {
                c.set_char(sym).set_fg(color);
            }
        }
    }
}

/// The sextant for a 2×3 pixel mask (bit 0 = top left, 1 = top right, 2 =
/// middle left … 5 = bottom right).
fn sextant(mask: u8) -> Option<char> {
    let m = (mask & 0x3F) as u32;
    match m {
        0 => None,
        63 => Some('█'),
        21 => Some('▌'),
        42 => Some('▐'),
        _ => char::from_u32(0x1FB00 + m - 1 - u32::from(m > 21) - u32::from(m > 42)),
    }
}

/// Draw `s` with sextants (2×3 pixels per cell), top-left at (x, y). Uses
/// [`ROWS_SMALL`] rows and [`width_small`] columns.
pub fn draw_small(buf: &mut Buffer, x: u16, y: u16, s: &str, color: Color) {
    let (w, px) = raster(s, false);
    let at = |cx: usize, cy: usize| cy < 7 && cx < w && px[cy * w + cx];
    for row in 0..ROWS_SMALL as usize {
        for col in 0..w.div_ceil(2) {
            let mut mask = 0u8;
            for (bit, (dx, dy)) in [(0, 0), (1, 0), (0, 1), (1, 1), (0, 2), (1, 2)].into_iter().enumerate() {
                if at(col * 2 + dx, row * 3 + dy) {
                    mask |= 1 << bit;
                }
            }
            if let Some(sym) = sextant(mask)
                && let Some(c) = buf.cell_mut((x + col as u16, y + row as u16))
            {
                c.set_char(sym).set_fg(color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn exact_keeps_lowercase_and_default_draws_capitals() {
        use ratatui::layout::Rect;
        let render = |exact: bool, s: &str| {
            let mut b = Buffer::empty(Rect::new(0, 0, 60, ROWS));
            if exact {
                draw_exact(&mut b, 0, 0, s, Color::White);
            } else {
                draw(&mut b, 0, 0, s, Color::White);
            }
            b
        };
        // a real Yandex device code is lowercase; it must not look like capitals
        assert_ne!(render(true, "d2x2xhho"), render(true, "D2X2XHHO"));
        assert_eq!(render(false, "d2x2xhho"), render(false, "D2X2XHHO"));
        // q and g must not look like the digit 9
        assert_ne!(render(true, "q"), render(true, "9"));
        assert_ne!(render(true, "g"), render(true, "9"));
        for c in 'a'..='z' {
            assert!(lower(c).is_some(), "missing lowercase glyph {c}");
            assert_ne!(lower(c), glyph(c), "lowercase {c} equals its capital");
        }
    }

    use super::*;
    use ratatui::layout::Rect;

    #[test]
    fn cyrillic_and_latin_are_supported() {
        assert!(supported("Дальний свет 2024"));
        assert!(supported("K7QM-4XWD"));
        assert!(!supported("東京"));
        assert_eq!(width("AB"), 11 + 1);
        assert_eq!(width_small("AB"), 6);
    }

    #[test]
    fn renders_without_panicking_and_stays_in_bounds() {
        let mut b = Buffer::empty(Rect::new(0, 0, 10, 4));
        draw(&mut b, 0, 0, "Привет мир", Color::White);
        draw_small(&mut b, 0, 0, "Привет мир", Color::White);
        let mut any = false;
        for y in 0..4 {
            for x in 0..10 {
                if b.cell((x, y)).is_some_and(|c| c.symbol() != " ") {
                    any = true;
                }
            }
        }
        assert!(any);
    }
}
