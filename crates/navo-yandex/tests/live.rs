//! Live tests against the real Yandex Music API. All are `#[ignore]`.
//!
//! Anonymous:   `cargo test -p navo-yandex --test live -- --ignored --test-threads=1`
//! With token:  `YANDEX_TOKEN=… cargo test -p navo-yandex --test live -- --ignored --test-threads=1`
//! (token tests are skipped silently when `YANDEX_TOKEN` is unset).

use navo_core::config::Config;
use navo_core::{PlaybackSource, Provider, ProviderKind, Quality, Track};
use navo_yandex::YandexProvider;
use std::io::Read;
use std::sync::Arc;

/// "Nothing Else Matters" (Metallica) – a long-lived catalogue track.
const KNOWN_TRACK: &str = "90947898";

fn anon() -> Arc<YandexProvider> {
    YandexProvider::with_token(&Config::default(), None).unwrap()
}

fn authed() -> Option<Arc<YandexProvider>> {
    let token = std::env::var("YANDEX_TOKEN").ok().filter(|t| !t.is_empty())?;
    Some(YandexProvider::with_token(&Config::default(), Some(token)).unwrap())
}

fn track(id: &str) -> Track {
    Track {
        provider: ProviderKind::Yandex,
        id: id.into(),
        title: String::new(),
        version: None,
        artists: vec![],
        album: None,
        duration_ms: 0,
        cover_url: None,
        explicit: false,
        available: true,
        liked: None,
        has_lyrics: true,
        has_synced_lyrics: true,
        extra: None,
    }
}

/// Read `n` bytes from the stream on a blocking thread.
async fn head(src: PlaybackSource, n: usize) -> (Vec<u8>, Option<String>, navo_core::StreamInfo) {
    let PlaybackSource::Stream(s) = src else { panic!("expected a stream") };
    let hint = s.format_hint.clone();
    let info = s.info.clone();
    let mut reader = s.reader;
    let bytes = tokio::task::spawn_blocking(move || {
        let mut buf = vec![0u8; n];
        reader.read_exact(&mut buf).map(|_| buf)
    })
    .await
    .unwrap()
    .expect("read stream");
    (bytes, hint, info)
}

fn assert_magic(bytes: &[u8], hint: Option<&str>) {
    let ok = match hint {
        Some("flac") => bytes.starts_with(b"fLaC"),
        Some("mp4") => &bytes[4..8] == b"ftyp",
        Some("mp3") => bytes.starts_with(b"ID3") || (bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0),
        Some("aac") => bytes[0] == 0xFF && bytes[1] & 0xF0 == 0xF0,
        _ => false,
    };
    assert!(ok, "bad magic for {hint:?}: {:02x?}", &bytes[..8]);
}

#[tokio::test]
#[ignore = "network"]
async fn anonymous_search() {
    let r = anon().search("Metallica").await.unwrap();
    assert!(!r.tracks.is_empty());
    assert!(r.artists.iter().any(|a| a.name == "Metallica"));
    assert!(r.tracks.iter().all(|t| t.provider == ProviderKind::Yandex && !t.id.is_empty()));
}

#[tokio::test]
#[ignore = "network"]
async fn device_code_request() {
    let flow = anon().begin_login().await.unwrap();
    match flow {
        navo_core::LoginFlow::DeviceCode { user_code, verification_url, .. } => {
            assert!(!user_code.is_empty());
            assert!(verification_url.starts_with("https://"));
        }
        other => panic!("unexpected flow {other:?}"),
    }
}

#[tokio::test]
#[ignore = "network"]
async fn anonymous_preview_stream_is_decrypted_mp3() {
    // Without a token get-file-info returns an encrypted 30 s preview.
    let src = anon().open(&track(KNOWN_TRACK), Quality::High).await.unwrap();
    let (bytes, hint, _) = head(src, 64 * 1024).await;
    assert_magic(&bytes, hint.as_deref());
}

#[tokio::test]
#[ignore = "network"]
async fn anonymous_album_and_artist() {
    let p = anon();
    let album = p.album_tracks("18031896").await.unwrap();
    assert!(album.len() > 10);
    assert!(!p.artist_tracks("3121").await.unwrap().is_empty());
}

#[tokio::test]
#[ignore = "network + YANDEX_TOKEN"]
async fn token_account_and_library() {
    let Some(p) = authed() else { return };
    match p.auth_state().await {
        navo_core::AuthState::LoggedIn(profile) => assert!(!profile.display_name.is_empty()),
        other => panic!("not logged in: {other:?}"),
    }
    let _ = p.liked_tracks().await.unwrap();
    let _ = p.playlists().await.unwrap();
}

#[tokio::test]
#[ignore = "network + YANDEX_TOKEN"]
async fn token_file_info_lossless_and_decrypt() {
    let Some(p) = authed() else { return };
    for q in [Quality::Lossless, Quality::High, Quality::Low] {
        let src = p.open(&track(KNOWN_TRACK), q).await.unwrap();
        let (bytes, hint, info) = head(src, 64 * 1024).await;
        eprintln!("{q:?}: {hint:?} {info:?}");
        assert_magic(&bytes, hint.as_deref());
    }
}

#[tokio::test]
#[ignore = "network + YANDEX_TOKEN"]
async fn token_lyrics_and_wave() {
    let Some(p) = authed() else { return };
    let lyr = p.lyrics(&track(KNOWN_TRACK)).await.unwrap();
    assert!(lyr.is_some_and(|l| !l.lines.is_empty()));
    let first = p.wave_start().await.unwrap();
    assert!(!first.is_empty());
    let next = p.wave_next(&first).await.unwrap();
    assert!(!next.is_empty());
}
