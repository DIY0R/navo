//! DTO → navo model conversion.

use crate::api::*;
use navo_core::tr;
use navo_core::{Album, AlbumRef, Artist, ArtistRef, Playlist, ProviderKind, Track};

const COVER_SIZE: &str = "400x400";

/// `avatars.yandex.net/get-music-content/…/%%` → `https://…/400x400`.
pub fn cover_url(uri: Option<&str>) -> Option<String> {
    let uri = uri?.trim();
    if uri.is_empty() {
        return None;
    }
    let uri = uri.replace("%%", COVER_SIZE);
    if uri.starts_with("http://") || uri.starts_with("https://") {
        Some(uri)
    } else {
        Some(format!("https://{}", uri.trim_start_matches('/')))
    }
}

fn non_empty(s: Option<String>) -> Option<String> {
    s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn artist_ref(a: &ArtistDto) -> Option<ArtistRef> {
    Some(ArtistRef { id: a.id.clone().unwrap_or_default(), name: non_empty(a.name.clone())? })
}

fn cover_of(c: Option<&CoverDto>) -> Option<&str> {
    let c = c?;
    c.uri.as_deref().or_else(|| c.items_uri.first().map(String::as_str))
}

/// Convert a track. `album_hint` supplies album info missing from the track
/// object itself (album pages).
pub fn track(t: TrackDto, album_hint: Option<&AlbumDto>) -> Option<Track> {
    let id = t.id?;
    let album_dto = t.albums.first().or(album_hint);
    let album = album_dto
        .and_then(|a| Some(AlbumRef { id: a.id.clone()?, title: a.title.clone().unwrap_or_default() }));
    let cover = cover_url(t.cover_uri.as_deref().or(t.og_image.as_deref()))
        .or_else(|| album_dto.and_then(|a| cover_url(a.cover_uri.as_deref().or(a.og_image.as_deref()))));
    let info = t.lyrics_info.unwrap_or_default();
    let synced = info.has_available_sync_lyrics.unwrap_or(false);
    let text = info.has_available_text_lyrics.or(t.lyrics_available).unwrap_or(false);
    Some(Track {
        provider: ProviderKind::Yandex,
        id,
        title: non_empty(t.title).unwrap_or_else(|| tr!("Без названия", "Untitled", "Nomsiz").to_string()),
        version: non_empty(t.version),
        artists: t.artists.iter().filter_map(artist_ref).collect(),
        album,
        duration_ms: t.duration_ms.unwrap_or(0),
        cover_url: cover,
        explicit: t.explicit.unwrap_or(false) || t.content_warning.as_deref() == Some("explicit"),
        available: t.available.unwrap_or(true),
        liked: None,
        has_lyrics: text || synced,
        has_synced_lyrics: synced,
        extra: None,
    })
}

pub fn tracks(list: impl IntoIterator<Item = TrackDto>) -> Vec<Track> {
    list.into_iter().filter_map(|t| track(t, None)).collect()
}

pub fn album(a: AlbumDto) -> Option<Album> {
    Some(Album {
        provider: ProviderKind::Yandex,
        id: a.id.clone()?,
        title: match (non_empty(a.title.clone()), non_empty(a.version.clone())) {
            (Some(t), Some(v)) => format!("{t} ({v})"),
            (Some(t), None) => t,
            (None, _) => tr!("Без названия", "Untitled", "Nomsiz").to_string(),
        },
        artists: a.artists.iter().filter_map(artist_ref).collect(),
        year: a.year.and_then(|y| u32::try_from(y).ok()),
        cover_url: cover_url(a.cover_uri.as_deref().or(a.og_image.as_deref())),
        track_count: a.track_count.and_then(|c| u32::try_from(c).ok()),
    })
}

pub fn artist(a: ArtistDto) -> Option<Artist> {
    Some(Artist {
        provider: ProviderKind::Yandex,
        id: a.id.clone()?,
        name: non_empty(a.name.clone())?,
        cover_url: cover_url(cover_of(a.cover.as_ref()).or(a.og_image.as_deref())),
        genres: a.genres,
    })
}

pub fn playlist(p: PlaylistDto) -> Option<Playlist> {
    let owner_uid = p.owner.as_ref().and_then(|o| o.uid.clone()).or(p.uid.clone())?;
    let kind = p.kind.clone()?;
    Some(Playlist {
        provider: ProviderKind::Yandex,
        id: format!("{owner_uid}:{kind}"),
        title: non_empty(p.title.clone())
            .unwrap_or_else(|| tr!("Плейлист", "Playlist", "Pleylist").to_string()),
        owner: p.owner.as_ref().and_then(|o| non_empty(o.name.clone()).or(non_empty(o.login.clone()))),
        description: non_empty(p.description.clone()),
        cover_url: cover_url(cover_of(p.cover.as_ref()).or(p.og_image.as_deref())),
        track_count: p.track_count.and_then(|c| u32::try_from(c).ok()),
        tracks_available: true,
    })
}

/// `trackId:albumId` (or just `trackId`) – the id form used by likes, rotor
/// queues and `/tracks`.
pub fn full_id(t: &Track) -> String {
    match &t.album {
        Some(a) if !a.id.is_empty() => format!("{}:{}", t.id, a.id),
        _ => t.id.clone(),
    }
}

/// `"owner:kind"` → (owner, kind).
pub fn split_playlist_id(id: &str) -> Option<(&str, &str)> {
    let (owner, kind) = id.split_once(':')?;
    (!owner.is_empty() && !kind.is_empty()).then_some((owner, kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture<T: serde::de::DeserializeOwned>(name: &str) -> T {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        serde_json::from_value(v["result"].clone()).unwrap()
    }

    #[test]
    fn covers() {
        assert_eq!(
            cover_url(Some("avatars.yandex.net/get-music-content/1/a/%%")).as_deref(),
            Some("https://avatars.yandex.net/get-music-content/1/a/400x400")
        );
        assert_eq!(cover_url(Some("")), None);
        assert_eq!(cover_url(Some("https://x/%%")).as_deref(), Some("https://x/400x400"));
    }

    #[test]
    fn search_conversion() {
        let s: SearchDto = fixture("search.json");
        let tracks = tracks(s.tracks.unwrap().results);
        let t = &tracks[0];
        assert_eq!(t.provider, ProviderKind::Yandex);
        assert_eq!(t.id, "106864613");
        assert_eq!(t.album.as_ref().unwrap().id, "23351031");
        assert_eq!(full_id(t), "106864613:23351031");
        assert!(t.cover_url.as_deref().unwrap().starts_with("https://"));
        assert!(t.cover_url.as_deref().unwrap().ends_with("400x400"));
        assert!(!t.artists.is_empty());
        assert!(tracks.iter().any(|t| t.explicit));
        let albums: Vec<_> = s.albums.unwrap().results.into_iter().filter_map(album).collect();
        assert_eq!(albums[0].year, Some(1991));
        assert!(albums[0].title.contains('('));
        let artists: Vec<_> = s.artists.unwrap().results.into_iter().filter_map(artist).collect();
        assert_eq!(artists[0].name, "Metallica");
        assert!(artists[0].cover_url.is_some());
        let pls: Vec<_> = s.playlists.unwrap().results.into_iter().filter_map(playlist).collect();
        assert_eq!(pls[0].id, "457553308:3121");
        assert_eq!(pls[0].owner.as_deref(), Some("Яндекс Музыка"));
    }

    #[test]
    fn album_tracks_get_album_hint() {
        let mut a: AlbumDto = fixture("album_with_tracks.json");
        let vols = std::mem::take(&mut a.volumes);
        let ts: Vec<_> = vols.into_iter().flatten().filter_map(|t| track(t, Some(&a))).collect();
        assert_eq!(ts.len(), 4);
        assert!(ts.iter().all(|t| t.album.is_some() && t.cover_url.is_some()));
    }

    #[test]
    fn playlist_ids() {
        assert_eq!(split_playlist_id("123:3"), Some(("123", "3")));
        assert_eq!(split_playlist_id("123"), None);
        assert_eq!(split_playlist_id(":3"), None);
    }
}
