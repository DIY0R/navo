//! Interface language: Russian, English or Uzbek.
//!
//! One process-wide setting, read on every string, so the TUI shows the new
//! language on the next frame after a change. Strings sit next to their use,
//! in all three languages:
//!
//! ```
//! use navo_core::{tr, trf};
//! let pause = tr!("пауза", "pause", "pauza");
//! let n = 3;
//! let found = trf!("найдено: {n}", "found: {n}", "topildi: {n}");
//! ```
//!
//! Uzbek uses the Latin alphabet in the project's spelling: ö ğ ş ç and ʼ.

use crate::config::Language;
use std::sync::atomic::{AtomicU8, Ordering};

static LANG: AtomicU8 = AtomicU8::new(Language::Ru as u8);

/// Switch the interface language.
pub fn set(lang: Language) {
    LANG.store(lang as u8, Ordering::Relaxed);
}

/// The interface language.
pub fn get() -> Language {
    match LANG.load(Ordering::Relaxed) {
        x if x == Language::En as u8 => Language::En,
        x if x == Language::Uz as u8 => Language::Uz,
        _ => Language::Ru,
    }
}

/// Pick the text for the current language: `tr!(ru, en, uz)`. Any three
/// expressions of one type, usually `&'static str` literals.
#[macro_export]
macro_rules! tr {
    ($ru:expr, $en:expr, $uz:expr $(,)?) => {
        match $crate::i18n::get() {
            $crate::config::Language::Ru => $ru,
            $crate::config::Language::En => $en,
            $crate::config::Language::Uz => $uz,
        }
    };
}

/// `format!` in the current language: `trf!("ru {x}", "en {x}", "uz {x}", args…)`.
#[macro_export]
macro_rules! trf {
    ($ru:literal, $en:literal, $uz:literal $(,)?) => {
        match $crate::i18n::get() {
            $crate::config::Language::Ru => ::std::format!($ru),
            $crate::config::Language::En => ::std::format!($en),
            $crate::config::Language::Uz => ::std::format!($uz),
        }
    };
    ($ru:literal, $en:literal, $uz:literal, $($arg:tt)+) => {
        match $crate::i18n::get() {
            $crate::config::Language::Ru => ::std::format!($ru, $($arg)+),
            $crate::config::Language::En => ::std::format!($en, $($arg)+),
            $crate::config::Language::Uz => ::std::format!($uz, $($arg)+),
        }
    };
}

impl Language {
    /// In the order the settings screen cycles through them.
    pub const ALL: [Language; 3] = [Language::Ru, Language::En, Language::Uz];

    /// The id in `config.toml`.
    pub fn code(self) -> &'static str {
        match self {
            Language::Ru => "ru",
            Language::En => "en",
            Language::Uz => "uz",
        }
    }

    /// The language's own name, the same in every interface language.
    pub fn native_name(self) -> &'static str {
        match self {
            Language::Ru => "Русский",
            Language::En => "English",
            Language::Uz => "Özbekça",
        }
    }

    /// The operating system's language, for the first start (no
    /// `config.toml` yet): Uzbek as Uzbek; Russian for Russian, Belarusian,
    /// Kazakh, Kyrgyz and Tajik; English for any other language. On Windows
    /// the display language, or the region format when the display language
    /// is English; elsewhere `LANGUAGE`, `LC_ALL`, `LC_MESSAGES`, `LANG`.
    /// Russian when the system does not say.
    pub fn system() -> Language {
        system_tag().and_then(|t| Language::from_tag(&t)).unwrap_or_default()
    }

    /// `ru-RU`, `uz_UZ.UTF-8@latin`, `en` … → a language; None for `C`/`POSIX`.
    pub fn from_tag(tag: &str) -> Option<Language> {
        let primary = tag.split(['-', '_', '.', '@', ':']).next().unwrap_or("").trim().to_ascii_lowercase();
        match primary.as_str() {
            "" | "c" | "posix" => None,
            "uz" => Some(Language::Uz),
            "ru" | "be" | "kk" | "ky" | "tg" => Some(Language::Ru),
            _ => Some(Language::En),
        }
    }
}

impl std::str::FromStr for Language {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.trim().to_ascii_lowercase();
        Language::ALL
            .into_iter()
            .find(|l| l.code() == s)
            .ok_or_else(|| trf!("неизвестный язык: {s}", "unknown language: {s}", "nomaʼlum til: {s}"))
    }
}

#[cfg(windows)]
fn system_tag() -> Option<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
        fn GetUserDefaultLCID() -> u32;
    }
    // SAFETY: no arguments; both return a language id in the low 10 bits
    let (ui, region) = unsafe { (u32::from(GetUserDefaultUILanguage()), GetUserDefaultLCID()) };
    let tag = |id: u32| match id & 0x3ff {
        0x00 => None,
        0x19 => Some("ru"),
        0x43 => Some("uz"),
        0x23 => Some("be"),
        0x3f => Some("kk"),
        0x40 => Some("ky"),
        0x28 => Some("tg"),
        _ => Some("en"),
    };
    // Windows in English with a Russian or Uzbek region format is common:
    // the region decides then
    match (tag(ui), tag(region)) {
        (Some("en") | None, Some(r)) if r != "en" => Some(r.to_string()),
        (ui, _) => ui.map(str::to_string),
    }
}

#[cfg(not(windows))]
fn system_tag() -> Option<String> {
    // LANGUAGE is a priority list (`uz:ru:en`), the others a single locale
    ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|k| std::env::var(k).ok())
        .find(|v| Language::from_tag(v).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags() {
        assert_eq!(Language::from_tag("ru-RU"), Some(Language::Ru));
        assert_eq!(Language::from_tag("uz_UZ.UTF-8@latin"), Some(Language::Uz));
        assert_eq!(Language::from_tag("kk_KZ.UTF-8"), Some(Language::Ru));
        assert_eq!(Language::from_tag("en_US.UTF-8"), Some(Language::En));
        assert_eq!(Language::from_tag("de-DE"), Some(Language::En));
        assert_eq!(Language::from_tag("uz:ru:en"), Some(Language::Uz));
        assert_eq!(Language::from_tag("C.UTF-8"), None);
        assert_eq!(Language::from_tag("POSIX"), None);
        assert_eq!(Language::from_tag(""), None);
    }

    #[test]
    fn codes_roundtrip() {
        for l in Language::ALL {
            assert_eq!(l.code().parse::<Language>(), Ok(l));
        }
        assert!("de".parse::<Language>().is_err());
    }

    #[test]
    fn macros_pick_the_language() {
        // the only test in this crate that switches the language
        let n = 2;
        for (l, want) in [(Language::En, "2 en"), (Language::Uz, "2 uz"), (Language::Ru, "2 ru")] {
            set(l);
            assert_eq!(get(), l);
            assert_eq!(tr!("ru", "en", "uz"), l.code());
            assert_eq!(trf!("{n} ru", "{n} en", "{n} uz"), want);
            assert_eq!(trf!("{} ru", "{} en", "{} uz", n), want);
        }
    }
}
