//! Lenient serde DTOs for the Yandex Music API.
//!
//! The API is undocumented and changes often, so every field is optional,
//! ids may be numbers or strings, and list items that fail to parse are
//! skipped instead of failing the whole response.

use serde::de::{DeserializeOwned, Deserializer};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Accepts a string, a number or null and yields `Option<String>`.
pub(crate) fn lenient_id<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::String(s) if !s.is_empty() => Some(s),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    })
}

/// A list where `null`/missing means empty and broken items are skipped.
pub(crate) fn lenient_vec<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    Ok(match Value::deserialize(d)? {
        Value::Array(items) => items
            .into_iter()
            .filter_map(|item| match serde_json::from_value(item) {
                Ok(v) => Some(v),
                Err(e) => {
                    tracing::debug!("yandex: skipping unparsable list item: {e}");
                    None
                }
            })
            .collect(),
        _ => Vec::new(),
    })
}

/// Like [`lenient_vec`] but for a list of lists (album volumes).
pub(crate) fn lenient_vec_vec<'de, D, T>(d: D) -> Result<Vec<Vec<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    Ok(match Value::deserialize(d)? {
        Value::Array(vols) => vols
            .into_iter()
            .map(|vol| match vol {
                Value::Array(items) => {
                    items.into_iter().filter_map(|i| serde_json::from_value(i).ok()).collect()
                }
                _ => Vec::new(),
            })
            .collect(),
        _ => Vec::new(),
    })
}

/// Number or numeric string → u64.
pub(crate) fn lenient_u64<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Number(n) => n.as_u64().or_else(|| n.as_f64().map(|f| f.max(0.0) as u64)),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    })
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CoverDto {
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub uri: Option<String>,
    #[serde(deserialize_with = "lenient_vec")]
    pub items_uri: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ArtistDto {
    #[serde(deserialize_with = "lenient_id")]
    pub id: Option<String>,
    pub name: Option<String>,
    pub cover: Option<CoverDto>,
    pub og_image: Option<String>,
    #[serde(deserialize_with = "lenient_vec")]
    pub genres: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AlbumDto {
    #[serde(deserialize_with = "lenient_id")]
    pub id: Option<String>,
    pub title: Option<String>,
    pub version: Option<String>,
    #[serde(deserialize_with = "lenient_u64")]
    pub year: Option<u64>,
    pub cover_uri: Option<String>,
    pub og_image: Option<String>,
    #[serde(deserialize_with = "lenient_u64")]
    pub track_count: Option<u64>,
    #[serde(deserialize_with = "lenient_vec")]
    pub artists: Vec<ArtistDto>,
    /// Only in `/albums/{id}/with-tracks`.
    #[serde(deserialize_with = "lenient_vec_vec")]
    pub volumes: Vec<Vec<TrackDto>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LyricsInfoDto {
    pub has_available_sync_lyrics: Option<bool>,
    pub has_available_text_lyrics: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TrackDto {
    #[serde(deserialize_with = "lenient_id")]
    pub id: Option<String>,
    pub title: Option<String>,
    pub version: Option<String>,
    #[serde(deserialize_with = "lenient_u64")]
    pub duration_ms: Option<u64>,
    #[serde(deserialize_with = "lenient_vec")]
    pub artists: Vec<ArtistDto>,
    #[serde(deserialize_with = "lenient_vec")]
    pub albums: Vec<AlbumDto>,
    pub cover_uri: Option<String>,
    pub og_image: Option<String>,
    pub available: Option<bool>,
    pub content_warning: Option<String>,
    pub explicit: Option<bool>,
    pub lyrics_available: Option<bool>,
    pub lyrics_info: Option<LyricsInfoDto>,
}

/// `{id, albumId, timestamp, track?}` – items of likes and playlists.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TrackShortDto {
    #[serde(deserialize_with = "lenient_id")]
    pub id: Option<String>,
    #[serde(deserialize_with = "lenient_id")]
    pub album_id: Option<String>,
    pub track: Option<TrackDto>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OwnerDto {
    #[serde(deserialize_with = "lenient_id")]
    pub uid: Option<String>,
    pub login: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlaylistDto {
    #[serde(deserialize_with = "lenient_id")]
    pub uid: Option<String>,
    #[serde(deserialize_with = "lenient_id")]
    pub kind: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub owner: Option<OwnerDto>,
    pub cover: Option<CoverDto>,
    pub og_image: Option<String>,
    #[serde(deserialize_with = "lenient_u64")]
    pub track_count: Option<u64>,
    #[serde(deserialize_with = "lenient_vec")]
    pub tracks: Vec<TrackShortDto>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, bound(deserialize = "T: DeserializeOwned"))]
pub struct SearchBlock<T> {
    #[serde(deserialize_with = "lenient_vec")]
    pub results: Vec<T>,
}

impl<T> Default for SearchBlock<T> {
    fn default() -> Self {
        Self { results: Vec::new() }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SearchDto {
    pub tracks: Option<SearchBlock<TrackDto>>,
    pub albums: Option<SearchBlock<AlbumDto>>,
    pub artists: Option<SearchBlock<ArtistDto>>,
    pub playlists: Option<SearchBlock<PlaylistDto>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AccountDto {
    #[serde(deserialize_with = "lenient_id")]
    pub uid: Option<String>,
    pub login: Option<String>,
    pub display_name: Option<String>,
    pub full_name: Option<String>,
    pub first_name: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlusDto {
    pub has_plus: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AccountStatusDto {
    pub account: Option<AccountDto>,
    pub plus: Option<PlusDto>,
    pub subscription: Option<Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct LibraryDto {
    #[serde(deserialize_with = "lenient_vec")]
    pub tracks: Vec<TrackShortDto>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct LikesDto {
    pub library: Option<LibraryDto>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ArtistTracksDto {
    #[serde(deserialize_with = "lenient_vec")]
    pub tracks: Vec<TrackDto>,
}

/// `/get-file-info` → `result.downloadInfo`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FileInfoDto {
    pub download_info: Option<DownloadInfoDto>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DownloadInfoDto {
    pub quality: Option<String>,
    pub codec: Option<String>,
    #[serde(deserialize_with = "lenient_u64")]
    pub bitrate: Option<u64>,
    pub transport: Option<String>,
    pub key: Option<String>,
    pub url: Option<String>,
    #[serde(deserialize_with = "lenient_vec")]
    pub urls: Vec<String>,
}

/// Old `/tracks/{id}/download-info` entries.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LegacyDownloadInfoDto {
    pub codec: Option<String>,
    #[serde(deserialize_with = "lenient_u64")]
    pub bitrate_in_kbps: Option<u64>,
    pub download_info_url: Option<String>,
    pub preview: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LyricsDto {
    pub download_url: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SequenceItemDto {
    pub track: Option<TrackDto>,
    pub liked: Option<bool>,
}

/// `/rotor/session/new` and `/rotor/session/{id}/tracks`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RotorSessionDto {
    pub radio_session_id: Option<String>,
    pub batch_id: Option<String>,
    #[serde(deserialize_with = "lenient_vec")]
    pub sequence: Vec<SequenceItemDto>,
    pub unknown_session: Option<bool>,
}

/// OAuth `/device/code`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct DeviceCodeDto {
    pub device_code: Option<String>,
    pub user_code: Option<String>,
    pub verification_url: Option<String>,
    #[serde(deserialize_with = "lenient_u64")]
    pub expires_in: Option<u64>,
    #[serde(deserialize_with = "lenient_u64")]
    pub interval: Option<u64>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

/// OAuth `/token` (success or error).
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct TokenDto {
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    #[serde(deserialize_with = "lenient_u64")]
    pub expires_in: Option<u64>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

/// Fields of the XML returned by a legacy `downloadInfoUrl`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadXml {
    pub host: String,
    pub path: String,
    pub ts: String,
    pub s: String,
}

impl DownloadXml {
    pub fn parse(xml: &str) -> Option<Self> {
        fn tag(xml: &str, name: &str) -> Option<String> {
            let open = format!("<{name}>");
            let close = format!("</{name}>");
            let start = xml.find(&open)? + open.len();
            let end = start + xml[start..].find(&close)?;
            Some(xml[start..end].trim().to_string())
        }
        Some(Self {
            host: tag(xml, "host")?,
            path: tag(xml, "path")?,
            ts: tag(xml, "ts")?,
            s: tag(xml, "s")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Value {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(path).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        v.get("result").cloned().unwrap_or(v)
    }

    #[test]
    fn parses_search() {
        let s: SearchDto = serde_json::from_value(fixture("search.json")).unwrap();
        let tracks = s.tracks.unwrap().results;
        assert_eq!(tracks.len(), 3);
        assert_eq!(tracks[0].id.as_deref(), Some("106864613"));
        assert!(tracks[0].duration_ms.unwrap() > 0);
        assert!(!s.albums.unwrap().results.is_empty());
        let artists = s.artists.unwrap().results;
        assert_eq!(artists[0].name.as_deref(), Some("Metallica"));
        assert!(artists[0].id.is_some());
        let pl = s.playlists.unwrap().results;
        assert!(pl[0].kind.is_some() && pl[0].uid.is_some());
    }

    #[test]
    fn parses_album_volumes() {
        let a: AlbumDto = serde_json::from_value(fixture("album_with_tracks.json")).unwrap();
        assert_eq!(a.id.as_deref(), Some("18031896"));
        assert_eq!(a.volumes.len(), 2);
        assert!(a.volumes.iter().all(|v| v.len() == 2));
    }

    #[test]
    fn parses_playlist_and_artist_tracks() {
        let p: PlaylistDto = serde_json::from_value(fixture("playlist.json")).unwrap();
        assert_eq!(p.tracks.len(), 3);
        assert!(p.tracks[0].track.as_ref().unwrap().title.is_some());
        let a: ArtistTracksDto = serde_json::from_value(fixture("artist_tracks.json")).unwrap();
        assert_eq!(a.tracks.len(), 3);
        let t: Vec<TrackDto> = serde_json::from_value(fixture("tracks.json")).unwrap();
        assert_eq!(t.len(), 2);
    }

    #[test]
    fn parses_download_infos() {
        let f: FileInfoDto = serde_json::from_value(fixture("file_info_preview.json")).unwrap();
        let d = f.download_info.unwrap();
        assert_eq!(d.transport.as_deref(), Some("encraw"));
        assert_eq!(d.key.as_ref().map(|k| k.len()), Some(32));
        assert!(!d.urls.is_empty());
        let l: Vec<LegacyDownloadInfoDto> = serde_json::from_value(fixture("download_info.json")).unwrap();
        assert_eq!(l[0].codec.as_deref(), Some("mp3"));
        let xml = std::fs::read_to_string(format!(
            "{}/tests/fixtures/download_info.xml",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let x = DownloadXml::parse(&xml).unwrap();
        assert_eq!(x.host, "api.music.yandex.net");
        assert!(x.path.starts_with('/'));
        assert_eq!(x.ts, "1a26073bed9");
    }

    #[test]
    fn lenient_parsing() {
        let t: TrackDto = serde_json::from_str(
            r#"{"id": 5, "artists": null, "albums": [{"id": "7"}, 42], "durationMs": "1000"}"#,
        )
        .unwrap();
        assert_eq!(t.id.as_deref(), Some("5"));
        assert!(t.artists.is_empty());
        assert_eq!(t.albums.len(), 1);
        assert_eq!(t.duration_ms, Some(1000));
        let likes: LikesDto = serde_json::from_str(
            r#"{"library": {"uid": 1, "revision": 3, "tracks": [{"id": "10", "albumId": "20", "timestamp": "x"}]}}"#,
        )
        .unwrap();
        let l = likes.library.unwrap();
        assert_eq!(l.tracks[0].album_id.as_deref(), Some("20"));
        let r: RotorSessionDto = serde_json::from_str(
            r#"{"radioSessionId": "s1", "batchId": "b1", "sequence": [{"type": "track", "track": {"id": "1"}, "liked": false}], "pumpkin": false}"#,
        )
        .unwrap();
        assert_eq!(r.sequence.len(), 1);
        assert_eq!(r.radio_session_id.as_deref(), Some("s1"));
    }
}
