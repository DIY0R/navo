//! Lyrics via `/tracks/{id}/lyrics` (signed) → LRC / text file.

use crate::api::LyricsDto;
use crate::client::{Client, Req, unix_now};
use crate::stream::lyrics_sign;
use navo_core::{Error, Lyrics, Result, Track};

/// Where the lyrics come from, as the lyrics view shows it.
pub fn source() -> &'static str {
    navo_core::tr!("Яндекс Музыка", "Yandex Music", "Yandex Music")
}

async fn fetch(client: &Client, track_id: &str, format: &str) -> Result<Option<String>> {
    let ts = unix_now();
    let req = Req::get(&format!("/tracks/{track_id}/lyrics"))
        .query("format", format)
        .query("timeStamp", ts)
        .query("sign", lyrics_sign(track_id, ts));
    let dto: LyricsDto = match client.send(req).await {
        Ok(d) => d,
        Err(Error::NotFound) => return Ok(None),
        Err(e) => return Err(e),
    };
    let Some(url) = dto.download_url.filter(|u| !u.is_empty()) else { return Ok(None) };
    let text = client.get_text(&url).await?;
    Ok(Some(text).filter(|t| !t.trim().is_empty()))
}

pub async fn lyrics(client: &Client, track: &Track) -> Result<Option<Lyrics>> {
    if !track.has_lyrics && !track.has_synced_lyrics {
        return Ok(None);
    }
    if track.has_synced_lyrics {
        match fetch(client, &track.id, "LRC").await {
            Ok(Some(t)) => return Ok(Some(Lyrics::from_lrc(&t, Some(source())))),
            Ok(None) => {}
            Err(e @ (Error::NotLoggedIn | Error::RateLimited)) => return Err(e),
            Err(e) => tracing::debug!("yandex: LRC lyrics failed: {e}"),
        }
    }
    Ok(fetch(client, &track.id, "TEXT").await?.map(|t| Lyrics::plain(&t, Some(source()))))
}
