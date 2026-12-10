//! Small text helpers: widths, truncation, Russian plurals, number formatting.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub fn width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

/// Truncate to `max` columns, adding `…` when cut.
pub fn truncate(s: &str, max: usize) -> String {
    if width(s) <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut w = 0;
    for ch in s.chars() {
        let cw = ch.width().unwrap_or(0);
        if w + cw > max - 1 {
            break;
        }
        out.push(ch);
        w += cw;
    }
    let trimmed = out.trim_end().len();
    out.truncate(trimmed);
    out.push('…');
    out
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
    format!("{} {}", thousands(n as u64), plural(n as u64, "трек", "трека", "треков"))
}

/// Sample rate in kHz with a Russian decimal comma: 44100 → "44,1 кГц".
pub fn khz(rate: u32) -> String {
    let k = rate as f64 / 1000.0;
    let s = if (k - k.round()).abs() < 0.05 { format!("{}", k.round() as u64) } else { format!("{k:.1}") };
    format!("{} кГц", s.replace('.', ","))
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
}
