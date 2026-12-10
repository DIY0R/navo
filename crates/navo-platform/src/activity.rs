//! Discord Rich Presence activity model (pure, unit-tested) – the IPC part
//! lives in `discord.rs`.

use navo_core::{NowPlaying, PlayState};

/// What we want Discord to show.
#[derive(Debug, Clone, PartialEq)]
pub struct ActivitySpec {
    /// Track title.
    pub details: String,
    /// Artists (prefixed with a pause marker when paused).
    pub state: String,
    /// Cover URL (Discord proxies external https images for Rich Presence).
    pub large_image: Option<String>,
    /// Album title, shown when hovering the cover.
    pub large_text: Option<String>,
    /// Unix seconds when the track (virtually) started; `None` when paused.
    pub start: Option<i64>,
    pub end: Option<i64>,
}

impl ActivitySpec {
    /// Same content, with timestamps within `tolerance_secs` (seek jitter).
    pub fn roughly_eq(&self, other: &Self, tolerance_secs: i64) -> bool {
        let ts_close = |a: Option<i64>, b: Option<i64>| match (a, b) {
            (Some(a), Some(b)) => (a - b).abs() <= tolerance_secs,
            (None, None) => true,
            _ => false,
        };
        self.details == other.details
            && self.state == other.state
            && self.large_image == other.large_image
            && self.large_text == other.large_text
            && ts_close(self.start, other.start)
            && ts_close(self.end, other.end)
    }
}

/// Discord requires 2..=128 characters per text field. Short values are
/// padded with U+2800 (a blank Discord does not trim).
pub fn fit_field(s: &str) -> String {
    let s = s.trim();
    let n = s.chars().count();
    if n > 128 {
        s.chars().take(127).collect::<String>() + "…"
    } else {
        let mut out = s.to_string();
        for _ in n..2 {
            out.push('\u{2800}');
        }
        out
    }
}

/// Build the activity for `now` at wall-clock `unix_now` (seconds).
/// `None` means "clear the presence".
pub fn build(now: &NowPlaying, unix_now: i64) -> Option<ActivitySpec> {
    let track = now.track.as_ref()?;
    if now.state == PlayState::Stopped {
        return None;
    }
    let artists = track.artist_line();
    let artists = if artists.is_empty() { "—".to_string() } else { artists };
    let paused = now.state == PlayState::Paused;
    let (start, end) = if paused {
        (None, None)
    } else {
        let start = unix_now - now.position.as_secs() as i64;
        let end = (track.duration_ms > 0).then(|| start + (track.duration_ms / 1000) as i64);
        (Some(start), end)
    };
    let large_image = track
        .cover_url
        .as_ref()
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
        .map(|u| u.chars().take(256).collect());
    Some(ActivitySpec {
        details: fit_field(&track.full_title()),
        state: fit_field(&if paused { format!("⏸ {artists}") } else { artists }),
        large_image,
        large_text: track.album.as_ref().map(|a| fit_field(&a.title)),
        start,
        end,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use navo_core::{AlbumRef, ArtistRef, ProviderKind, Track};
    use std::time::Duration;

    fn track() -> Track {
        Track {
            provider: ProviderKind::Yandex,
            id: "1".into(),
            title: "Song".into(),
            version: Some("Live".into()),
            artists: vec![
                ArtistRef { id: "a".into(), name: "A".into() },
                ArtistRef { id: "b".into(), name: "B".into() },
            ],
            album: Some(AlbumRef { id: "x".into(), title: "Album".into() }),
            duration_ms: 200_000,
            cover_url: Some("https://example.com/c.jpg".into()),
            explicit: false,
            available: true,
            liked: None,
            has_lyrics: false,
            has_synced_lyrics: false,
            extra: None,
        }
    }

    fn now(state: PlayState, pos: u64) -> NowPlaying {
        NowPlaying { track: Some(track()), state, position: Duration::from_secs(pos), cover_path: None }
    }

    #[test]
    fn playing_has_timestamps() {
        let a = build(&now(PlayState::Playing, 30), 1000).unwrap_or_else(|| panic!("no activity"));
        assert_eq!(a.details, "Song (Live)");
        assert_eq!(a.state, "A, B");
        assert_eq!(a.start, Some(970));
        assert_eq!(a.end, Some(1170));
        assert_eq!(a.large_image.as_deref(), Some("https://example.com/c.jpg"));
        assert_eq!(a.large_text.as_deref(), Some("Album"));
    }

    #[test]
    fn paused_and_stopped() {
        let a = build(&now(PlayState::Paused, 30), 1000).unwrap_or_else(|| panic!("no activity"));
        assert_eq!(a.start, None);
        assert!(a.state.starts_with('⏸'));
        assert_eq!(build(&now(PlayState::Stopped, 0), 1000), None);
        let mut n = now(PlayState::Playing, 0);
        n.track = None;
        assert_eq!(build(&n, 1000), None);
    }

    #[test]
    fn field_limits() {
        assert_eq!(fit_field("ab"), "ab");
        assert_eq!(fit_field("a").chars().count(), 2);
        assert_eq!(fit_field("").chars().count(), 2);
        let long = "x".repeat(300);
        assert_eq!(fit_field(&long).chars().count(), 128);
    }

    #[test]
    fn rough_equality_ignores_small_drift() {
        let a = build(&now(PlayState::Playing, 30), 1000).unwrap_or_else(|| panic!("no activity"));
        let b = build(&now(PlayState::Playing, 31), 1002).unwrap_or_else(|| panic!("no activity"));
        assert!(a.roughly_eq(&b, 2));
        let c = build(&now(PlayState::Playing, 90), 1000).unwrap_or_else(|| panic!("no activity"));
        assert!(!a.roughly_eq(&c, 2));
    }
}
