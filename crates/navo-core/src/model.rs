//! Domain model shared by all providers and the UI.

use crate::tr;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use std::time::Duration;

/// Which music service an item comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Yandex,
    Spotify,
    /// Built-in offline demo (screenshots, `navo --demo`).
    Demo,
}

impl ProviderKind {
    /// Real services, in UI order.
    pub const SERVICES: [ProviderKind; 2] = [ProviderKind::Yandex, ProviderKind::Spotify];

    /// Stable machine id: `yandex`, `spotify`, `demo`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Yandex => "yandex",
            Self::Spotify => "spotify",
            Self::Demo => "demo",
        }
    }
    /// Full display name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Yandex => tr!("Яндекс Музыка", "Yandex Music", "Yandex Music"),
            Self::Spotify => "Spotify",
            Self::Demo => "Demo",
        }
    }
    /// Short display name for tabs / badges.
    pub fn short(self) -> &'static str {
        match self {
            Self::Yandex => tr!("Яндекс", "Yandex", "Yandex"),
            Self::Spotify => "Spotify",
            Self::Demo => "Demo",
        }
    }
    /// Brand colour for the provider badge (sRGB).
    pub fn brand_rgb(self) -> [u8; 3] {
        match self {
            Self::Yandex => [0xFF, 0xCC, 0x00],
            Self::Spotify => [0x1E, 0xD7, 0x60],
            Self::Demo => [0x9B, 0x8C, 0xFF],
        }
    }
}

impl fmt::Display for ProviderKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for ProviderKind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "yandex" | "ya" | "ym" | "яндекс" => Ok(Self::Yandex),
            "spotify" | "sp" => Ok(Self::Spotify),
            "demo" => Ok(Self::Demo),
            other => Err(format!("unknown provider: {other}")),
        }
    }
}

/// Requested stream quality. Providers fall back to the best available.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    /// Saves traffic (~128–192 kbps).
    Low,
    /// Best lossy (AAC 256 / MP3 320).
    #[default]
    High,
    /// FLAC when the subscription allows it.
    Lossless,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ArtistRef {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AlbumRef {
    pub id: String,
    pub title: String,
}

/// A playable track.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub provider: ProviderKind,
    /// Provider-native id (Yandex track id, Spotify track id).
    pub id: String,
    pub title: String,
    /// Subtitle such as "Remix", "Live" (Yandex `version`).
    pub version: Option<String>,
    pub artists: Vec<ArtistRef>,
    pub album: Option<AlbumRef>,
    pub duration_ms: u64,
    /// Ready-to-fetch cover URL, roughly 400×400.
    pub cover_url: Option<String>,
    pub explicit: bool,
    /// False when the service says the track can't be played (region, rights…).
    pub available: bool,
    /// Like state if known.
    pub liked: Option<bool>,
    pub has_lyrics: bool,
    pub has_synced_lyrics: bool,
    /// Provider-specific extra key (e.g. Spotify URI, Yandex batch id). Opaque to the UI.
    pub extra: Option<String>,
}

impl Track {
    pub fn duration(&self) -> Duration {
        Duration::from_millis(self.duration_ms)
    }
    /// "Artist A, Artist B"
    pub fn artist_line(&self) -> String {
        self.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
    }
    /// "Title (Version)"
    pub fn full_title(&self) -> String {
        match &self.version {
            Some(v) if !v.is_empty() => format!("{} ({v})", self.title),
            _ => self.title.clone(),
        }
    }
    /// Globally unique key: `yandex:12345`.
    pub fn key(&self) -> String {
        format!("{}:{}", self.provider.id(), self.id)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Album {
    pub provider: ProviderKind,
    pub id: String,
    pub title: String,
    pub artists: Vec<ArtistRef>,
    pub year: Option<u32>,
    pub cover_url: Option<String>,
    pub track_count: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artist {
    pub provider: ProviderKind,
    pub id: String,
    pub name: String,
    pub cover_url: Option<String>,
    pub genres: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub provider: ProviderKind,
    /// Provider-native id (Yandex: `"{owner_uid}:{kind}"`, Spotify: playlist id).
    pub id: String,
    pub title: String,
    pub owner: Option<String>,
    pub description: Option<String>,
    pub cover_url: Option<String>,
    pub track_count: Option<u32>,
    /// False when the provider can only show metadata (e.g. Spotify playlists you don't own).
    pub tracks_available: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SearchResults {
    pub tracks: Vec<Track>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
    pub playlists: Vec<Playlist>,
}

impl SearchResults {
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
            && self.albums.is_empty()
            && self.artists.is_empty()
            && self.playlists.is_empty()
    }
}

/// The logged-in account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserProfile {
    pub display_name: String,
    pub login: Option<String>,
    /// Human readable plan, e.g. "Яндекс Плюс", "Premium". None = free / unknown.
    pub subscription: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricLine {
    pub at_ms: u64,
    pub text: String,
}

/// Song lyrics, synced (LRC) or plain.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lyrics {
    pub lines: Vec<LyricLine>,
    pub synced: bool,
    /// Attribution, e.g. "LRCLIB", "Яндекс Музыка".
    pub source: Option<String>,
}

impl Lyrics {
    /// Plain (unsynced) lyrics.
    pub fn plain(text: &str, source: Option<&str>) -> Self {
        Self {
            lines: text.lines().map(|l| LyricLine { at_ms: 0, text: l.trim_end().to_string() }).collect(),
            synced: false,
            source: source.map(str::to_string),
        }
    }

    /// Parse LRC (`[mm:ss.xx] text`, several time tags per line allowed).
    /// Metadata tags like `[ar:…]` are skipped. Falls back to plain lyrics when
    /// the text has no time tags.
    pub fn from_lrc(text: &str, source: Option<&str>) -> Self {
        let mut lines = Vec::new();
        for raw in text.lines() {
            let mut rest = raw.trim();
            let mut stamps = Vec::new();
            while let Some(stripped) = rest.strip_prefix('[') {
                let Some(end) = stripped.find(']') else { break };
                let tag = &stripped[..end];
                match parse_lrc_time(tag) {
                    Some(ms) => stamps.push(ms),
                    None if stamps.is_empty() => {
                        // metadata tag like [ar:Artist]; skip the whole line
                        stamps.clear();
                        rest = "";
                        break;
                    }
                    None => break,
                }
                rest = stripped[end + 1..].trim_start();
            }
            for ms in stamps {
                lines.push(LyricLine { at_ms: ms, text: rest.trim().to_string() });
            }
        }
        if lines.is_empty() {
            return Self::plain(text, source);
        }
        lines.sort_by_key(|l| l.at_ms);
        Self { lines, synced: true, source: source.map(str::to_string) }
    }

    /// Index of the line being sung at `pos` (synced lyrics only).
    pub fn line_at(&self, pos: Duration) -> Option<usize> {
        if !self.synced || self.lines.is_empty() {
            return None;
        }
        let ms = pos.as_millis() as u64;
        match self.lines.partition_point(|l| l.at_ms <= ms) {
            0 => None,
            n => Some(n - 1),
        }
    }
}

fn parse_lrc_time(tag: &str) -> Option<u64> {
    // mm:ss, mm:ss.xx, mm:ss.xxx, mm:ss:xx
    let (min, rest) = tag.split_once(':')?;
    let min: u64 = min.trim().parse().ok()?;
    let (sec, frac) = match rest.find(['.', ':']) {
        Some(i) => (&rest[..i], &rest[i + 1..]),
        None => (rest, ""),
    };
    let sec: u64 = sec.trim().parse().ok()?;
    if sec >= 60 {
        return None;
    }
    let frac_ms = if frac.is_empty() {
        0
    } else {
        let digits: String = frac.chars().take(3).collect();
        let v: u64 = digits.parse().ok()?;
        match digits.len() {
            1 => v * 100,
            2 => v * 10,
            _ => v,
        }
    };
    Some(min * 60_000 + sec * 1000 + frac_ms)
}

/// Format a duration as `m:ss` (or `h:mm:ss`).
pub fn format_duration(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lrc_parsing() {
        let l = Lyrics::from_lrc(
            "[ar:Someone]\n[00:01.50]Hello\n[00:03.00][00:10.250]Again\n\n[00:05]Plain",
            None,
        );
        assert!(l.synced);
        let at: Vec<_> = l.lines.iter().map(|l| (l.at_ms, l.text.as_str())).collect();
        assert_eq!(at, vec![(1500, "Hello"), (3000, "Again"), (5000, "Plain"), (10250, "Again")]);
        assert_eq!(l.line_at(Duration::from_millis(1000)), None);
        assert_eq!(l.line_at(Duration::from_millis(3100)), Some(1));
        assert_eq!(l.line_at(Duration::from_secs(60)), Some(3));
    }

    #[test]
    fn lrc_without_tags_is_plain() {
        let l = Lyrics::from_lrc("just\ntext", Some("x"));
        assert!(!l.synced);
        assert_eq!(l.lines.len(), 2);
        assert_eq!(l.line_at(Duration::from_secs(1)), None);
    }

    #[test]
    fn durations() {
        assert_eq!(format_duration(Duration::from_secs(65)), "1:05");
        assert_eq!(format_duration(Duration::from_secs(3725)), "1:02:05");
    }

    #[test]
    fn provider_parse() {
        assert_eq!("YA".parse::<ProviderKind>().unwrap(), ProviderKind::Yandex);
        assert!("x".parse::<ProviderKind>().is_err());
    }
}
