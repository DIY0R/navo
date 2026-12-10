//! Lyrics from [LRCLIB](https://lrclib.net) – free, keyless, synced LRC.
//!
//! Provider-agnostic: any crate with a track title / artist / duration can use it.

use navo_core::{Error, Lyrics, Result};
use serde::Deserialize;
use std::time::Duration;

/// User agent LRCLIB asks clients to send.
pub const USER_AGENT: &str = concat!("navo/", env!("CARGO_PKG_VERSION"), " (https://github.com/DIY0R/navo)");

const DEFAULT_BASE: &str = "https://lrclib.net";

/// Track metadata used for the lookup.
#[derive(Debug, Clone, Default)]
pub struct LyricsQuery<'a> {
    pub track_name: &'a str,
    pub artist_name: &'a str,
    pub album_name: Option<&'a str>,
    pub duration: Option<Duration>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcRecord {
    #[serde(default)]
    instrumental: bool,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

#[derive(Clone)]
pub struct LrcLib {
    http: reqwest::Client,
    base: String,
}

impl LrcLib {
    pub fn new(http: reqwest::Client) -> Self {
        Self::with_base(http, DEFAULT_BASE)
    }

    pub fn with_base(http: reqwest::Client, base: &str) -> Self {
        Self { http, base: base.trim_end_matches('/').to_string() }
    }

    /// `GET /api/get`. `Ok(None)` when LRCLIB has no lyrics for the track.
    pub async fn get(&self, q: &LyricsQuery<'_>) -> Result<Option<Lyrics>> {
        let mut params: Vec<(&str, String)> =
            vec![("track_name", q.track_name.to_string()), ("artist_name", q.artist_name.to_string())];
        if let Some(album) = q.album_name.filter(|a| !a.is_empty()) {
            params.push(("album_name", album.to_string()));
        }
        if let Some(d) = q.duration {
            // LRCLIB matches duration within ±2 s; send whole seconds.
            params.push(("duration", ((d.as_millis() + 500) / 1000).to_string()));
        }
        let resp = self
            .http
            .get(format!("{}/api/get", self.base))
            .query(&params)
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .map_err(|e| Error::network(format!("LRCLIB: {e}")))?;
        match resp.status() {
            s if s == reqwest::StatusCode::NOT_FOUND => return Ok(None),
            s if s == reqwest::StatusCode::TOO_MANY_REQUESTS => return Err(Error::RateLimited),
            s if !s.is_success() => return Err(Error::api(format!("LRCLIB {s}"))),
            _ => {}
        }
        let body = resp.text().await.map_err(|e| Error::network(format!("LRCLIB: {e}")))?;
        parse_record(&body)
    }
}

/// Turn an LRCLIB JSON record into [`Lyrics`].
pub fn parse_record(body: &str) -> Result<Option<Lyrics>> {
    let rec: LrcRecord = serde_json::from_str(body).map_err(|e| Error::api(format!("LRCLIB: {e}")))?;
    if let Some(synced) = rec.synced_lyrics.as_deref().filter(|s| !s.trim().is_empty()) {
        return Ok(Some(Lyrics::from_lrc(synced, Some("LRCLIB"))));
    }
    if let Some(plain) = rec.plain_lyrics.as_deref().filter(|s| !s.trim().is_empty()) {
        return Ok(Some(Lyrics::plain(plain, Some("LRCLIB"))));
    }
    let _ = rec.instrumental;
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synced_preferred() {
        let body = r#"{"id":3396226,"trackName":"I Want to Live","artistName":"Borislav Slavov",
            "albumName":"Baldur's Gate 3","duration":233,"instrumental":false,
            "plainLyrics":"I feel your breath upon my neck\nA soft caress",
            "syncedLyrics":"[00:17.12] I feel your breath upon my neck\n[00:20.30] A soft caress"}"#;
        let l = parse_record(body).unwrap().unwrap();
        assert!(l.synced);
        assert_eq!(l.lines.len(), 2);
        assert_eq!(l.lines[1].at_ms, 20_300);
        assert_eq!(l.source.as_deref(), Some("LRCLIB"));
    }

    #[test]
    fn plain_fallback_and_instrumental() {
        let l = parse_record(r#"{"plainLyrics":"a\nb","syncedLyrics":null}"#).unwrap().unwrap();
        assert!(!l.synced);
        assert_eq!(l.lines.len(), 2);
        assert!(
            parse_record(r#"{"instrumental":true,"plainLyrics":null,"syncedLyrics":null}"#)
                .unwrap()
                .is_none()
        );
    }

    /// Live test: `cargo test -p navo-spotify -- --ignored lrclib_live`
    #[tokio::test]
    #[ignore = "needs network"]
    async fn lrclib_live() {
        let lib = LrcLib::new(reqwest::Client::new());
        let q = LyricsQuery {
            track_name: "I Want to Live",
            artist_name: "Borislav Slavov",
            album_name: Some("Baldur's Gate 3 (Original Game Soundtrack)"),
            duration: Some(Duration::from_secs(233)),
        };
        let l = lib.get(&q).await.unwrap().expect("lyrics");
        assert!(!l.lines.is_empty());
        let none = LyricsQuery {
            track_name: "zzqxj no such song 1234",
            artist_name: "nobody qq",
            ..Default::default()
        };
        assert!(lib.get(&none).await.unwrap().is_none());
    }
}
