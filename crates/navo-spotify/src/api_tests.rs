//! Endpoint + DTO tests against a fake Spotify server, fed with fixtures
//! modelled on the examples in the Web API reference (post Feb-2026 shape).

use crate::api::WebApi;
use crate::auth::{Auth, now_secs};
use crate::dto::*;
use crate::store::{self, MemoryStore, SecretStore};
use crate::testutil::{FakeHttp, FakeResponse};
use navo_core::Error;
use std::sync::Arc;

macro_rules! fx {
    ($name:literal) => {
        include_str!(concat!("../tests/fixtures/", $name))
    };
}

fn ok(body: &str) -> FakeResponse {
    FakeResponse { status: 200, headers: vec![], body: body.to_string() }
}

fn api(base: &str) -> WebApi {
    let store = Arc::new(MemoryStore::default());
    store.set(store::ACCESS_TOKEN, "tok").unwrap();
    store.set(store::REFRESH_TOKEN, "ref").unwrap();
    store.set(store::EXPIRES_AT, &(now_secs() + 3600).to_string()).unwrap();
    let auth = Arc::new(Auth::new(reqwest::Client::new(), base, Some("cid".into()), store));
    WebApi::new(reqwest::Client::new(), base, auth)
}

#[test]
fn track_fixture() {
    let t: TrackObject = serde_json::from_str(fx!("track_full.json")).unwrap();
    let m = t.to_model(None).unwrap();
    assert_eq!(m.id, "11dFghVXANMlKmJXsNCbNl");
    assert_eq!(m.title, "Cut To The Feeling");
    assert_eq!(m.artist_line(), "Pitbull, Guest");
    assert_eq!(m.album.as_ref().unwrap().title, "Pea Harmony");
    assert_eq!(m.cover_url.as_deref(), Some("https://i.scdn.co/image/ab67616d00001e02300"));
    assert_eq!(m.duration_ms, 207959);
    assert!(m.explicit && m.available);
    assert_eq!(m.extra.as_deref(), Some("spotify:track:11dFghVXANMlKmJXsNCbNl"));
}

#[test]
fn me_fixture_without_product() {
    let me: Me = serde_json::from_str(fx!("me.json")).unwrap();
    let p = me.to_profile();
    assert_eq!(p.display_name, "Ivan");
    assert_eq!(p.login.as_deref(), Some("ivan123"));
    assert_eq!(p.subscription, None);
    assert_eq!(p.avatar_url.as_deref(), Some("https://i.scdn.co/image/ab6775700000ee85big"));
    let bare: Me = serde_json::from_str(r#"{"id":"x","display_name":null,"images":null}"#).unwrap();
    assert_eq!(bare.to_profile().display_name, "x");
}

#[tokio::test]
async fn search_endpoint() {
    let srv = FakeHttp::start(vec![ok(fx!("search.json"))]).await;
    let r = api(&srv.base).search("pitbull").await.unwrap();
    let req = &srv.requests()[0];
    assert!(
        req.starts_with("GET /search?q=pitbull&type=track%2Calbum%2Cartist%2Cplaylist&limit=10 "),
        "{req}"
    );
    assert!(req.to_lowercase().contains("authorization: bearer tok"));
    assert_eq!(r.tracks.unwrap().items.len(), 1);
    let artists = r.artists.unwrap().items;
    let a = artists[0].to_model().unwrap();
    assert_eq!(a.cover_url.as_deref(), Some("https://i.scdn.co/image/artist320"));
    assert_eq!(a.genres.len(), 2);
    let al = r.albums.unwrap().items[0].to_model().unwrap();
    assert_eq!(al.year, Some(1981));
    assert_eq!(al.track_count, Some(9));
    // null entry skipped, HTML stripped, not ours
    let pls = r.playlists.unwrap().items;
    assert_eq!(pls.len(), 1);
    let p = pls[0].to_model(Some("ivan123")).unwrap();
    assert!(!p.tracks_available);
    assert_eq!(p.description.as_deref(), Some("New music from Drake & more"));
    assert_eq!(p.track_count, Some(50));
}

#[tokio::test]
async fn saved_tracks_paginate() {
    let srv = FakeHttp::start(vec![ok(fx!("saved_tracks_1.json")), ok(fx!("saved_tracks_2.json"))]).await;
    let tracks = api(&srv.base).saved_tracks().await.unwrap();
    assert_eq!(tracks.len(), 2);
    assert!(tracks.iter().all(|t| t.liked == Some(true)));
    let reqs = srv.requests();
    assert!(reqs[0].starts_with("GET /me/tracks?limit=50 "));
    // `next` link (api.spotify.com) is rebased onto the configured server
    assert!(reqs[1].starts_with("GET /me/tracks?offset=1&limit=50 "), "{}", reqs[1]);
}

#[tokio::test]
async fn playlists_and_items() {
    let srv = FakeHttp::start(vec![ok(fx!("playlists.json")), ok(fx!("playlist_items.json"))]).await;
    let api = api(&srv.base);
    let pls = api.my_playlists().await.unwrap();
    let models: Vec<_> = pls.iter().filter_map(|p| p.to_model(Some("ivan123"))).collect();
    assert_eq!(models.len(), 2);
    assert!(models[0].tracks_available);
    assert!(!models[1].tracks_available);
    assert_eq!(models[0].owner.as_deref(), Some("Ivan123"));
    let items = api.playlist_items("3cEYpjA9oz9GiPac4AsH4n").await.unwrap();
    // item, fallback `track`, episode skipped, local file skipped
    assert_eq!(
        items.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(),
        vec!["Cut To The Feeling", "Second"]
    );
    assert!(
        srv.requests()[1]
            .starts_with("GET /playlists/3cEYpjA9oz9GiPac4AsH4n/items?limit=100&additional_types=track ")
    );
}

#[tokio::test]
async fn album_tracks_use_album_cover() {
    let srv = FakeHttp::start(vec![ok(fx!("album.json")), ok(fx!("album_tracks_2.json"))]).await;
    let tracks = api(&srv.base).album_tracks("2up3OPMp9Tb4dAKM2erWXQ").await.unwrap();
    assert_eq!(tracks.len(), 2);
    for t in &tracks {
        assert_eq!(t.cover_url.as_deref(), Some("https://i.scdn.co/image/ab67616d00001e02300"));
        assert_eq!(t.album.as_ref().unwrap().id, "2up3OPMp9Tb4dAKM2erWXQ");
    }
    let reqs = srv.requests();
    assert!(reqs[0].starts_with("GET /albums/2up3OPMp9Tb4dAKM2erWXQ "));
    assert!(reqs[1].starts_with("GET /albums/2up3OPMp9Tb4dAKM2erWXQ/tracks?offset=1&limit=1 "));
}

#[tokio::test]
async fn artist_albums_endpoint() {
    let srv = FakeHttp::start(vec![ok(fx!("artist_albums.json"))]).await;
    let albums = api(&srv.base).artist_albums("0TnOYISbd1XYRBk9myaseg").await.unwrap();
    assert_eq!(albums.len(), 1);
    assert!(
        srv.requests()[0].starts_with(
            "GET /artists/0TnOYISbd1XYRBk9myaseg/albums?include_groups=album%2Csingle&limit=10 "
        )
    );
}

#[tokio::test]
async fn library_save_and_remove() {
    let srv = FakeHttp::start(vec![ok(""), ok("")]).await;
    let api = api(&srv.base);
    api.set_saved("spotify:track:abc", true).await.unwrap();
    api.set_saved("spotify:track:abc", false).await.unwrap();
    let reqs = srv.requests();
    assert!(reqs[0].starts_with("PUT /me/library?uris=spotify%3Atrack%3Aabc "), "{}", reqs[0]);
    assert!(reqs[1].starts_with("DELETE /me/library?uris=spotify%3Atrack%3Aabc "));
}

#[tokio::test]
async fn devices_and_player() {
    let srv = FakeHttp::start(vec![
        ok(fx!("devices.json")),
        ok(fx!("player.json")),
        FakeResponse { status: 204, headers: vec![], body: String::new() },
    ])
    .await;
    let api = api(&srv.base);
    let devices = api.devices().await.unwrap();
    assert_eq!(devices.len(), 3);
    assert_eq!(crate::connect::choose_device(&devices).unwrap().id.as_deref(), Some("pc1"));
    let st = api.player_state().await.unwrap().unwrap();
    assert_eq!(st.item_id().as_deref(), Some("11dFghVXANMlKmJXsNCbNl"));
    assert_eq!(st.progress_ms, Some(42000));
    assert!(st.is_playing);
    assert!(api.player_state().await.unwrap().is_none());
}

#[tokio::test]
async fn rate_limit_retry_then_give_up() {
    let r429 = |secs: &str| FakeResponse {
        status: 429,
        headers: vec![("Retry-After".into(), secs.into())],
        body: String::new(),
    };
    let srv = FakeHttp::start(vec![r429("0"), ok(fx!("me.json")), r429("120")]).await;
    let api = api(&srv.base);
    assert_eq!(api.me().await.unwrap().id.as_deref(), Some("ivan123"));
    assert!(matches!(api.me().await, Err(Error::RateLimited)));
}

#[tokio::test]
async fn unauthorized_refreshes_once() {
    let srv = FakeHttp::start(vec![
        FakeResponse {
            status: 401,
            headers: vec![],
            body: r#"{"error":{"status":401,"message":"The access token expired"}}"#.into(),
        },
        ok(r#"{"access_token":"tok2","expires_in":3600}"#),
        ok(fx!("me.json")),
    ])
    .await;
    let api = api(&srv.base);
    assert!(api.me().await.is_ok());
    let reqs = srv.requests();
    assert!(reqs[1].starts_with("POST /api/token"));
    assert!(reqs[2].to_lowercase().contains("authorization: bearer tok2"));
}

#[tokio::test]
async fn error_mapping() {
    let srv = FakeHttp::start(vec![
        FakeResponse { status: 403, headers: vec![], body: r#"{"error":{"status":403,"message":"Player command failed: Premium required","reason":"PREMIUM_REQUIRED"}}"#.into() },
        FakeResponse { status: 404, headers: vec![], body: r#"{"error":{"status":404,"message":"Not found."}}"#.into() },
        FakeResponse { status: 403, headers: vec![], body: r#"{"error":{"status":403,"message":"Check settings on developer.spotify.com/dashboard, the user may not be registered."}}"#.into() },
    ])
    .await;
    let api = api(&srv.base);
    assert!(matches!(api.me().await, Err(Error::SubscriptionRequired(_))));
    assert!(matches!(api.me().await, Err(Error::NotFound)));
    assert!(matches!(api.me().await, Err(Error::NeedsSetup(_))));
}
