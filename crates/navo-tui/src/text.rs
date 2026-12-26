//! Small text helpers: grapheme-safe widths and truncation, emoji filtering,
//! Russian plurals, number formatting, the "decrypt" scramble.
//!
//! Everything the UI draws goes through [`clean`]: emoji, flags and other
//! characters that Windows Terminal takes from the colour emoji font are
//! dropped, so names like `Mexico Cartel🇲🇽` never produce half glyphs or
//! misaligned columns.

use navo_core::tr;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Display width in columns of an already [`clean`] string.
pub fn width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

/// Could this character be (part of) an emoji cluster or a zero-width
/// oddity? A cheap pre-check so plain Latin / Cyrillic text takes no slow path.
fn suspicious(c: char) -> bool {
    let cp = c as u32;
    cp >= 0x2300 || (0x200B..=0x200F).contains(&cp) || (0x0300..=0x036F).contains(&cp)
}

/// Is this grapheme cluster something Windows Terminal would render from the
/// emoji font (or otherwise break the grid)?
fn is_emoji_cluster(g: &str) -> bool {
    g.chars().any(|c| {
        let cp = c as u32;
        // U+1F000..=1FAFF: emoji blocks, regional indicators (flags), pictographs;
        // sextants at U+1FB00 stay. Then ZWJ, VS16, keycap, tag sequences.
        matches!(cp, 0x1F000..=0x1FAFF | 0x200D | 0xFE0F | 0x20E3 | 0xE0020..=0xE007F)
            || ((0x2300..=0x2BFF).contains(&cp) && EMOJI_PRESENTATION_BMP.contains(&c))
    })
}

/// Characters below U+1F000 that default to emoji presentation (Unicode
/// `Emoji_Presentation=Yes`): rendered as colour tiles in Windows Terminal.
const EMOJI_PRESENTATION_BMP: &[char] = &[
    '⌚', '⌛', '⏩', '⏪', '⏫', '⏬', '⏰', '⏳', '⏸', '⏹', '⏺', '⏭', '⏮', '◽', '◾', '☔', '☕', '♈',
    '♉', '♊', '♋', '♌', '♍', '♎', '♏', '♐', '♑', '♒', '♓', '♿', '⚓', '⚡', '⚪', '⚫', '⚽',
    '⚾', '⛄', '⛅', '⛎', '⛔', '⛪', '⛲', '⛳', '⛵', '⛺', '⛽', '✅', '✊', '✋', '✨', '❌', '❎',
    '❓', '❔', '❕', '❗', '➕', '➖', '➗', '➰', '➿', '⬛', '⬜', '⭐', '⭕',
];

/// Drop emoji / flag clusters and other zero-width oddities, collapse the
/// spaces they leave behind. Returns the input unchanged when nothing had to go.
pub fn clean(s: &str) -> std::borrow::Cow<'_, str> {
    if !s.chars().any(suspicious) || !s.graphemes(true).any(|g| is_emoji_cluster(g) || width(g) == 0) {
        return std::borrow::Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    for g in s.graphemes(true) {
        if is_emoji_cluster(g) || (width(g) == 0 && g != "\u{200B}") {
            continue;
        }
        out.push_str(g);
    }
    // "Mexico Cartel " → "Mexico Cartel"
    let trimmed = out.trim_end();
    let n = trimmed.len();
    out.truncate(n);
    std::borrow::Cow::Owned(out)
}

/// Truncate to `max` columns, adding `…` when cut. Never splits a grapheme
/// cluster or a wide character.
pub fn truncate(s: &str, max: usize) -> std::borrow::Cow<'_, str> {
    let s = clean(s);
    if width(&s) <= max {
        return s;
    }
    if max == 0 {
        return std::borrow::Cow::Borrowed("");
    }
    let mut out = String::new();
    let mut w = 0;
    for g in s.graphemes(true) {
        let gw = width(g);
        if w + gw > max - 1 {
            break;
        }
        out.push_str(g);
        w += gw;
    }
    let trimmed = out.trim_end().len();
    out.truncate(trimmed);
    out.push('…');
    std::borrow::Cow::Owned(out)
}

/// Russian plural: `plural(5, "трек", "трека", "треков")`.
pub fn plural<'a>(n: u64, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    let (m10, m100) = (n % 10, n % 100);
    if m10 == 1 && m100 != 11 {
        one
    } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
        few
    } else {
        many
    }
}

/// `12345` → `12 345` (thin space as thousands separator).
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('\u{2009}');
        }
        out.push(ch);
    }
    out
}

/// "248 треков"
pub fn count_tracks(n: usize) -> String {
    count(n as u64, ["трек", "трека", "треков"], ["track", "tracks"], "trek")
}

/// `n` and its noun in the interface language: Russian has three plural
/// forms, English two, Uzbek keeps the singular after a number.
pub fn count(n: u64, ru: [&str; 3], en: [&str; 2], uz: &str) -> String {
    let word = tr!(plural(n, ru[0], ru[1], ru[2]), if n == 1 { en[0] } else { en[1] }, uz);
    format!("{} {word}", thousands(n))
}

/// Sample rate in kHz, with a decimal comma in Russian and Uzbek:
/// 44100 → "44,1 кГц" / "44.1 kHz" / "44,1 kGs".
pub fn khz(rate: u32) -> String {
    let k = rate as f64 / 1000.0;
    let s = if (k - k.round()).abs() < 0.05 { format!("{}", k.round() as u64) } else { format!("{k:.1}") };
    tr!(format!("{} кГц", s.replace('.', ",")), format!("{s} kHz"), format!("{} kGs", s.replace('.', ",")))
}

/// Zero-padded index `[07]` – width grows with the list.
pub fn index(i: usize, total: usize) -> String {
    let digits = total.max(1).to_string().len().max(2);
    format!("{:0digits$}", i + 1)
}

/// Characters the "decrypt" effect cycles through.
const SCRAMBLE: &[char] = &['#', '$', '%', '&', '*', '+', '=', '?', '@', '^', '~', '0', '1', '7', 'x', '/'];

/// The "decrypt" effect: graphemes settle left to right as `progress` goes
/// 0 → 1; the unsettled tail shows scramble characters that change with
/// `frame`. Width is preserved (wide clusters are replaced by two chars).
pub fn decrypt(s: &str, progress: f32, frame: u32) -> String {
    let s = clean(s);
    if progress >= 1.0 {
        return s.into_owned();
    }
    let gs: Vec<&str> = s.graphemes(true).collect();
    let n = gs.len();
    let settled = ((progress.clamp(0.0, 1.0) * (n as f32 + 2.0)) as usize).min(n);
    let mut out = String::with_capacity(s.len());
    for (i, g) in gs.iter().enumerate() {
        if i < settled || *g == " " {
            out.push_str(g);
            continue;
        }
        let w = width(g).max(1);
        for k in 0..w {
            let h = (i as u32)
                .wrapping_mul(2654435761)
                .wrapping_add(frame.wrapping_mul(40503))
                .wrapping_add(k as u32);
            out.push(SCRAMBLE[(h >> 7) as usize % SCRAMBLE.len()]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plurals() {
        assert_eq!(count_tracks(1), "1 трек");
        assert_eq!(count_tracks(3), "3 трека");
        assert_eq!(count_tracks(11), "11 треков");
        assert_eq!(count_tracks(248), "248 треков");
        assert_eq!(count_tracks(1021), "1\u{2009}021 трек");
    }

    #[test]
    fn truncation() {
        assert_eq!(truncate("Привет мир", 6), "Приве…");
        assert_eq!(truncate("abc", 3), "abc");
        assert_eq!(khz(44100), "44,1 кГц");
        assert_eq!(khz(48000), "48 кГц");
    }

    #[test]
    fn emoji_and_flags_are_dropped() {
        assert_eq!(clean("Mexico Cartel🇲🇽"), "Mexico Cartel");
        assert_eq!(clean("Лето ☀️ 2024"), "Лето  2024");
        assert_eq!(clean("fire 🔥🔥 mix"), "fire  mix");
        assert_eq!(clean("👨‍👩‍👧 family"), " family");
        // text symbols we rely on survive
        assert_eq!(clean("♥ ♪ ● ▶ ⇄ ↻ ⌕ · …"), "♥ ♪ ● ▶ ⇄ ↻ ⌕ · …");
        assert_eq!(clean("plain"), "plain");
        // truncation of a name with a flag never leaves half a flag behind
        let t = truncate("Mexico Cartel🇲🇽", 10);
        assert_eq!(t, "Mexico Ca…");
        assert_eq!(width(&t), 10);
    }

    #[test]
    fn wide_characters_are_not_split() {
        // CJK is 2 columns wide
        assert_eq!(truncate("東京の夜", 5), "東京…");
        assert_eq!(width(&truncate("東京の夜", 5)), 5);
        assert_eq!(width(&truncate("東京の夜", 4)), 3);
    }

    #[test]
    fn decrypt_keeps_width_and_settles() {
        let s = "Дальний свет";
        assert_eq!(decrypt(s, 1.0, 3), s);
        let d = decrypt(s, 0.0, 3);
        assert_eq!(width(&d), width(s));
        assert_ne!(d, s);
        assert!(decrypt(s, 0.5, 3).starts_with("Дальн"));
        assert_eq!(width(&decrypt("東京", 0.0, 1)), 4);
        assert_eq!(index(6, 40), "07");
        assert_eq!(index(6, 400), "007");
    }
}
