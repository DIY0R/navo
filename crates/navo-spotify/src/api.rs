//! Thin Spotify Web API client: auth header, 401 → refresh once, 429 →
//! `Retry-After`, error mapping, paging.

use crate::auth::Auth;
use crate::dto::*;
use navo_core::{Error, Result, Track};
use navo_core::{tr, trf};
use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use std::sync::Arc;
use std::time::Duration;

pub const DEFAULT_API_BASE: &str = "https://api.spotify.com/v1";
/// Search returns at most 10 per type in development mode.
pub const SEARCH_LIMIT: u32 = 10;
/// Waits longer than this turn into [`Error::RateLimited`] instead of sleeping.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(5);
/// Safety cap for "fetch all pages" loops.
const MAX_PAGES: usize = 200;

pub struct WebApi {
    http: reqwest::Client,
    base: String,
    pub auth: Arc<Auth>,
}

impl WebApi {
    pub fn new(http: reqwest::Client, base: &str, auth: Arc<Auth>) -> Self {
        Self { http, base: base.trim_end_matches('/').to_string(), auth }
    }

    /// Absolute URL for `path` (`/me/tracks`) or a `next` link from Spotify.
    fn url(&self, path_or_url: &str) -> String {
        if let Some(rest) = path_or_url.strip_prefix(DEFAULT_API_BASE) {
            format!("{}{rest}", self.base)
        } else if path_or_url.starts_with("http://") || path_or_url.starts_with("https://") {
            path_or_url.to_string()
        } else {
            format!("{}{path_or_url}", self.base)
        }
    }

    /// Send a request; returns the body of a 2xx response (may be empty).
    pub async fn send(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<&serde_json::Value>,
    ) -> Result<String> {
        let mut token = self.auth.access_token().await?;
        let mut refreshed = false;
        let mut waited = false;
        loop {
            let mut req = self
                .http
                .request(method.clone(), self.url(path))
                .bearer_auth(&token)
                .timeout(Duration::from_secs(20));
            if !query.is_empty() {
                req = req.query(query);
            }
            req = match body {
                Some(b) => req.json(b),
                // Spotify wants a Content-Length on body-less PUT/POST.
                None if method == Method::PUT || method == Method::POST => req.header("Content-Length", "0"),
                None => req,
            };
            let resp = req.send().await.map_err(Error::network)?;
            let status = resp.status();
            if status.is_success() {
                return resp.text().await.map_err(Error::network);
            }
            match status {
                StatusCode::UNAUTHORIZED if !refreshed => {
                    refreshed = true;
                    token = self.auth.force_refresh(&token).await?;
                    continue;
                }
                StatusCode::TOO_MANY_REQUESTS => {
                    let wait = resp
                        .headers()
                        .get(reqwest::header::RETRY_AFTER)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.trim().parse::<u64>().ok())
                        .map(Duration::from_secs)
                        .unwrap_or(Duration::from_secs(1));
                    if !waited && wait <= MAX_RETRY_AFTER {
                        waited = true;
                        tracing::debug!("spotify: 429, retrying after {wait:?}");
                        tokio::time::sleep(wait).await;
                        continue;
                    }
                    return Err(Error::RateLimited);
                }
                _ => {}
            }
            let text = resp.text().await.unwrap_or_default();
            return Err(map_error(status, &text));
        }
    }

    pub async fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, String)]) -> Result<T> {
        let body = self.send(Method::GET, path, query, None).await?;
        parse(&body)
    }

    /// Follow `next` links until the end (or the page cap).
    pub async fn get_all<T: DeserializeOwned>(&self, path: &str, query: &[(&str, String)]) -> Result<Vec<T>> {
        let first: Paging<T> = self.get(path, query).await?;
        self.collect_pages(first).await
    }

    async fn collect_pages<T: DeserializeOwned>(&self, first: Paging<T>) -> Result<Vec<T>> {
        let mut out = first.items;
        let mut next = first.next;
        let mut pages = 1;
        while let Some(url) = next.take() {
            if pages >= MAX_PAGES {
                tracing::warn!("spotify: page cap reached, list truncated");
                break;
            }
            let page: Paging<T> = self.get(&url, &[]).await?;
            out.extend(page.items);
            next = page.next;
            pages += 1;
        }
        Ok(out)
    }

    // ---- endpoints -------------------------------------------------------

    pub async fn me(&self) -> Result<Me> {
        self.get("/me", &[]).await
    }

    pub async fn search(&self, query: &str) -> Result<SearchResponse> {
        self.get(
            "/search",
            &[
                ("q", query.to_string()),
                ("type", "track,album,artist,playlist".to_string()),
                ("limit", SEARCH_LIMIT.to_string()),
            ],
        )
        .await
    }

    pub async fn saved_tracks(&self) -> Result<Vec<Track>> {
        let items: Vec<SavedTrack> = self.get_all("/me/tracks", &[("limit", "50".into())]).await?;
        Ok(items
            .iter()
            .filter_map(|s| s.track.as_ref()?.to_model(None))
            .map(|mut t| {
                t.liked = Some(true);
                t
            })
            .collect())
    }

    pub async fn my_playlists(&self) -> Result<Vec<SimplifiedPlaylist>> {
        self.get_all("/me/playlists", &[("limit", "50".into())]).await
    }

    pub async fn playlist_items(&self, id: &str) -> Result<Vec<Track>> {
        let items: Vec<PlaylistItem> = self
            .get_all(
                &format!("/playlists/{}/items", enc(id)),
                &[("limit", "100".into()), ("additional_types", "track".into())],
            )
            .await?;
        Ok(items.iter().filter_map(PlaylistItem::to_model).collect())
    }

    /// `GET /albums/{id}` plus the remaining track pages; the album object
    /// supplies the cover for every track.
    pub async fn album_tracks(&self, id: &str) -> Result<Vec<Track>> {
        let full: FullAlbum = self.get(&format!("/albums/{}", enc(id)), &[]).await?;
        let raw = match full.tracks {
            Some(p) => self.collect_pages(p).await?,
            None => self.get_all(&format!("/albums/{}/tracks", enc(id)), &[("limit", "50".into())]).await?,
        };
        Ok(raw.iter().filter_map(|t| t.to_model(Some(&full.album))).collect())
    }

    pub async fn artist_albums(&self, id: &str) -> Result<Vec<SimplifiedAlbum>> {
        let page: Paging<SimplifiedAlbum> = self
            .get(
                &format!("/artists/{}/albums", enc(id)),
                &[("include_groups", "album,single".into()), ("limit", "10".into())],
            )
            .await?;
        Ok(page.items)
    }

    pub async fn set_saved(&self, uri: &str, saved: bool) -> Result<()> {
        let method = if saved { Method::PUT } else { Method::DELETE };
        self.send(method, "/me/library", &[("uris", uri.to_string())], None).await.map(|_| ())
    }

    pub async fn devices(&self) -> Result<Vec<Device>> {
        Ok(self.get::<Devices>("/me/player/devices", &[]).await?.devices)
    }

    /// `None` when nothing is playing (204).
    pub async fn player_state(&self) -> Result<Option<PlayerState>> {
        let body = self.send(Method::GET, "/me/player", &[], None).await?;
        if body.trim().is_empty() {
            return Ok(None);
        }
        parse(&body).map(Some)
    }

    pub async fn player_put(
        &self,
        path: &str,
        device: Option<&str>,
        extra: &[(&str, String)],
        body: Option<serde_json::Value>,
    ) -> Result<()> {
        let mut q: Vec<(&str, String)> = extra.to_vec();
        if let Some(d) = device {
            q.push(("device_id", d.to_string()));
        }
        self.send(Method::PUT, path, &q, body.as_ref()).await.map(|_| ())
    }
}

fn enc(id: &str) -> String {
    url::form_urlencoded::byte_serialize(id.as_bytes()).collect()
}

fn parse<T: DeserializeOwned>(body: &str) -> Result<T> {
    serde_json::from_str(body).map_err(|e| {
        Error::api(trf!(
            "неожиданный ответ Spotify: {e}",
            "unexpected Spotify response: {e}",
            "Spotifyning kutilmagan javobi: {e}"
        ))
    })
}

pub fn map_error(status: StatusCode, body: &str) -> Error {
    let parsed = serde_json::from_str::<ApiErrorBody>(body).ok();
    let message = parsed.as_ref().and_then(|b| b.error.message.clone()).unwrap_or_default();
    let reason = parsed.as_ref().and_then(|b| b.error.reason.clone()).unwrap_or_default();
    match status {
        StatusCode::UNAUTHORIZED => Error::NotLoggedIn,
        StatusCode::NOT_FOUND => Error::NotFound,
        StatusCode::TOO_MANY_REQUESTS => Error::RateLimited,
        StatusCode::FORBIDDEN
            if reason == "PREMIUM_REQUIRED" || message.to_lowercase().contains("premium") =>
        {
            Error::SubscriptionRequired("Spotify Premium".into())
        }
        StatusCode::FORBIDDEN if message.to_lowercase().contains("user may not be registered") => {
            Error::NeedsSetup(
                tr!(
                    "добавьте свой аккаунт в User Management приложения на developer.spotify.com",
                    "add your account to the app's User Management on developer.spotify.com",
                    "akkauntingizni developer.spotify.com dagi ilovaning User Management bölimiga qöşing"
                )
                .into(),
            )
        }
        s => {
            let msg = if message.is_empty() {
                format!("HTTP {}", s.as_u16())
            } else {
                format!("{message} ({})", s.as_u16())
            };
            Error::api(msg)
        }
    }
}
