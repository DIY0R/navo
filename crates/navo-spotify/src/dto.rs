//! Spotify Web API JSON (post February-2026 shape) and conversion into the
//! navo model. Everything that Spotify has removed or may omit is optional.

use navo_core::{Album, AlbumRef, Artist, ArtistRef, Playlist, ProviderKind, Track, UserProfile};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};

/// Deserialize a list, silently dropping `null` / malformed entries (search
/// results may contain `null` playlists, playlists may contain episodes…).
fn lenient_vec<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let raw: Option<Vec<serde_json::Value>> = Option::deserialize(d)?;
    Ok(raw
        .unwrap_or_default()
        .into_iter()
        .filter(|v| !v.is_null())
        .filter_map(|v| match serde_json::from_value(v) {
            Ok(t) => Some(t),
            Err(e) => {
                tracing::debug!("spotify: skipping malformed list entry: {e}");
                None
            }
        })
        .collect())
}

fn null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

#[derive(Debug, Clone, Deserialize)]
pub struct Paging<T: DeserializeOwned> {
    #[serde(deserialize_with = "lenient_vec", default = "Vec::new")]
    pub items: Vec<T>,
    #[serde(default)]
    pub next: Option<String>,
    #[serde(default)]
    pub total: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Image {
    pub url: String,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
}

/// Pick a cover around 300–640 px (Spotify gives 640, 300, 64).
pub fn pick_image(images: &[Image]) -> Option<String> {
    let mut sized: Vec<&Image> = images.iter().collect();
    sized.sort_by_key(|i| i.width.unwrap_or(0));
    sized.iter().find(|i| i.width.unwrap_or(0) >= 300).or_else(|| sized.last()).map(|i| i.url.clone())
}

#[derive(Debug, Clone, Deserialize)]
pub struct SimplifiedArtist {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub name: String,
}

impl SimplifiedArtist {
    fn to_ref(&self) -> ArtistRef {
        ArtistRef { id: self.id.clone().unwrap_or_default(), name: self.name.clone() }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SimplifiedAlbum {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "lenient_vec")]
    pub images: Vec<Image>,
    #[serde(default, deserialize_with = "lenient_vec")]
    pub artists: Vec<SimplifiedArtist>,
    #[serde(default)]
    pub release_date: Option<String>,
    #[serde(default)]
    pub total_tracks: Option<u32>,
    #[serde(default)]
    pub album_type: Option<String>,
}

impl SimplifiedAlbum {
    pub fn to_model(&self) -> Option<Album> {
        Some(Album {
            provider: ProviderKind::Spotify,
            id: self.id.clone()?,
            title: self.name.clone(),
            artists: self.artists.iter().map(SimplifiedArtist::to_ref).collect(),
            year: self.release_date.as_deref().and_then(|d| d.get(..4)).and_then(|y| y.parse().ok()),
            cover_url: pick_image(&self.images),
            track_count: self.total_tracks,
        })
    }
}

/// Track object (full or simplified – album is absent in album track lists).
#[derive(Debug, Clone, Deserialize)]
pub struct TrackObject {
    /// `null` for local files.
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "lenient_vec")]
    pub artists: Vec<SimplifiedArtist>,
    #[serde(default)]
    pub album: Option<SimplifiedAlbum>,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub explicit: bool,
    /// Present when a `market` is applied (or with a user token).
    #[serde(default)]
    pub is_playable: Option<bool>,
    #[serde(default)]
    pub is_local: bool,
    #[serde(default)]
    pub uri: Option<String>,
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
}

impl TrackObject {
    /// `album` overrides the track's own album (album track lists carry none).
    pub fn to_model(&self, album: Option<&SimplifiedAlbum>) -> Option<Track> {
        if self.kind.as_deref().is_some_and(|k| k != "track") {
            return None;
        }
        let id = self.id.clone().filter(|i| !i.is_empty())?;
        let album = album.or(self.album.as_ref());
        Some(Track {
            provider: ProviderKind::Spotify,
            id: id.clone(),
            title: self.name.clone(),
            version: None,
            artists: self.artists.iter().map(SimplifiedArtist::to_ref).collect(),
            album: album.and_then(|a| Some(AlbumRef { id: a.id.clone()?, title: a.name.clone() })),
            duration_ms: self.duration_ms,
            cover_url: album.and_then(|a| pick_image(&a.images)),
            explicit: self.explicit,
            available: self.is_playable.unwrap_or(true) && !self.is_local,
            liked: None,
            // Unknown until LRCLIB is asked; `true` makes the UI try.
            has_lyrics: true,
            has_synced_lyrics: false,
            extra: Some(self.uri.clone().unwrap_or_else(|| format!("spotify:track:{id}"))),
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SavedTrack {
    #[serde(default)]
    pub track: Option<TrackObject>,
}

/// Entry of `GET /playlists/{id}/items`. The track lives in `item`; older
/// responses used `track` (kept as a fallback).
#[derive(Debug, Clone, Deserialize)]
pub struct PlaylistItem {
    #[serde(default)]
    pub item: Option<serde_json::Value>,
    #[serde(default)]
    pub track: Option<serde_json::Value>,
}

impl PlaylistItem {
    pub fn to_model(&self) -> Option<Track> {
        let v = self.item.as_ref().filter(|v| !v.is_null()).or(self.track.as_ref())?;
        let t: TrackObject = serde_json::from_value(v.clone()).ok()?;
        t.to_model(None)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct FullArtist {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "lenient_vec")]
    pub images: Vec<Image>,
    #[serde(default, deserialize_with = "lenient_vec")]
    pub genres: Vec<String>,
}

impl FullArtist {
    pub fn to_model(&self) -> Option<Artist> {
        Some(Artist {
            provider: ProviderKind::Spotify,
            id: self.id.clone()?,
            name: self.name.clone(),
            cover_url: pick_image(&self.images),
            genres: self.genres.clone(),
        })
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PlaylistOwner {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ItemsRef {
    #[serde(default)]
    pub total: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SimplifiedPlaylist {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default, deserialize_with = "lenient_vec")]
    pub images: Vec<Image>,
    #[serde(default, deserialize_with = "null_default")]
    pub owner: PlaylistOwner,
    #[serde(default)]
    pub collaborative: bool,
    /// New name (Feb 2026).
    #[serde(default)]
    pub items: Option<ItemsRef>,
    /// Deprecated name, kept as a fallback.
    #[serde(default)]
    pub tracks: Option<ItemsRef>,
}

impl SimplifiedPlaylist {
    /// `my_id` = the logged-in user's id; only own playlists return items in
    /// development mode.
    pub fn to_model(&self, my_id: Option<&str>) -> Option<Playlist> {
        let owner_id = self.owner.id.as_deref();
        let own = matches!((owner_id, my_id), (Some(o), Some(m)) if o == m);
        Some(Playlist {
            provider: ProviderKind::Spotify,
            id: self.id.clone()?,
            title: self.name.clone(),
            owner: self.owner.display_name.clone().or_else(|| self.owner.id.clone()),
            description: self.description.clone().filter(|d| !d.is_empty()).map(|d| strip_html(&d)),
            cover_url: pick_image(&self.images),
            track_count: self.items.as_ref().or(self.tracks.as_ref()).and_then(|i| i.total),
            tracks_available: own,
        })
    }
}

/// Playlist descriptions may contain `<a href=…>` links and HTML entities.
fn strip_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

#[derive(Debug, Clone, Deserialize)]
pub struct SearchResponse {
    #[serde(default)]
    pub tracks: Option<Paging<TrackObject>>,
    #[serde(default)]
    pub albums: Option<Paging<SimplifiedAlbum>>,
    #[serde(default)]
    pub artists: Option<Paging<FullArtist>>,
    #[serde(default)]
    pub playlists: Option<Paging<SimplifiedPlaylist>>,
}

/// `GET /albums/{id}` – the first page of tracks is embedded.
#[derive(Debug, Clone, Deserialize)]
pub struct FullAlbum {
    #[serde(flatten)]
    pub album: SimplifiedAlbum,
    #[serde(default)]
    pub tracks: Option<Paging<TrackObject>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Me {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default, deserialize_with = "lenient_vec")]
    pub images: Vec<Image>,
    /// Removed from `/me` in Feb 2026; still parsed in case it comes back.
    #[serde(default)]
    pub product: Option<String>,
}

impl Me {
    pub fn to_profile(&self) -> UserProfile {
        UserProfile {
            display_name: self
                .display_name
                .clone()
                .filter(|n| !n.is_empty())
                .or_else(|| self.id.clone())
                .unwrap_or_else(|| "Spotify".to_string()),
            login: self.id.clone(),
            subscription: match self.product.as_deref() {
                Some("premium") => Some("Premium".to_string()),
                _ => None,
            },
            avatar_url: pick_image(&self.images),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Device {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub is_active: bool,
    #[serde(default)]
    pub is_restricted: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub name: String,
    #[serde(default, rename = "type", deserialize_with = "null_default")]
    pub kind: String,
    #[serde(default)]
    pub volume_percent: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Devices {
    #[serde(default, deserialize_with = "lenient_vec")]
    pub devices: Vec<Device>,
}

/// `GET /me/player`.
#[derive(Debug, Clone, Deserialize)]
pub struct PlayerState {
    #[serde(default)]
    pub device: Option<Device>,
    #[serde(default)]
    pub progress_ms: Option<u64>,
    #[serde(default)]
    pub is_playing: bool,
    #[serde(default)]
    pub item: Option<serde_json::Value>,
}

impl PlayerState {
    pub fn item_id(&self) -> Option<String> {
        self.item.as_ref()?.get("id")?.as_str().map(str::to_string)
    }
    pub fn item_duration_ms(&self) -> Option<u64> {
        self.item.as_ref()?.get("duration_ms")?.as_u64()
    }
}

/// `{"error":{"status":403,"message":"…"}}`
#[derive(Debug, Clone, Deserialize)]
pub struct ApiErrorBody {
    pub error: ApiErrorInner,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApiErrorInner {
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}
