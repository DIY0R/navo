//! Manual probe for the Yandex provider.
//!
//! ```text
//! cargo run -p navo-yandex --example ym_probe -- search <query>
//! cargo run -p navo-yandex --example ym_probe -- login             # device code, stores tokens
//! cargo run -p navo-yandex --example ym_probe -- status
//! cargo run -p navo-yandex --example ym_probe -- open <track_id> [lossless|high|low] [out_file]
//! cargo run -p navo-yandex --example ym_probe -- lyrics <track_id>
//! cargo run -p navo-yandex --example ym_probe -- wave
//! cargo run -p navo-yandex --example ym_probe -- likes
//! ```
//! Set `YANDEX_TOKEN` to use a token without touching the secret store;
//! set `NAVO_HOME=/tmp/navo` to keep `login` out of your real store.

use navo_core::config::Config;
use navo_core::{AuthState, LoginFlow, LoginPoll, PlaybackSource, Provider, ProviderKind, Quality, Track};
use navo_yandex::YandexProvider;
use std::io::Read;
use std::sync::Arc;

fn bare(id: &str) -> Track {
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

fn print_tracks(tracks: &[Track]) {
    for t in tracks {
        println!(
            "{:>12}  {} — {}  [{}]{}",
            t.id,
            t.artist_line(),
            t.full_title(),
            navo_core::format_duration(t.duration()),
            if t.has_synced_lyrics { " ♪" } else { "" }
        );
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let config = Config::default();
    let p: Arc<YandexProvider> = match std::env::var("YANDEX_TOKEN") {
        Ok(t) if !t.is_empty() => YandexProvider::with_token(&config, Some(t))?,
        _ => YandexProvider::new(&config)?,
    };
    match args.first().map(String::as_str) {
        Some("search") => {
            let r = p.search(&args[1..].join(" ")).await?;
            print_tracks(&r.tracks);
            for a in &r.albums {
                println!("album  {:>10}  {} ({:?})", a.id, a.title, a.year);
            }
            for a in &r.artists {
                println!("artist {:>10}  {}", a.id, a.name);
            }
            for pl in &r.playlists {
                println!("list   {:>16}  {}", pl.id, pl.title);
            }
        }
        Some("status") => println!("{:?}", p.auth_state().await),
        Some("login") => {
            if let LoginFlow::DeviceCode { user_code, verification_url, poll_interval, .. } =
                p.begin_login().await?
            {
                println!("Open {verification_url} and enter code: {user_code}");
                loop {
                    tokio::time::sleep(poll_interval).await;
                    match p.poll_login().await? {
                        LoginPoll::Pending => continue,
                        other => {
                            println!("{other:?}");
                            break;
                        }
                    }
                }
            }
        }
        Some("open") => {
            let id = args.get(1).ok_or("track id?")?;
            let q = match args.get(2).map(String::as_str) {
                Some("lossless") => Quality::Lossless,
                Some("low") => Quality::Low,
                _ => Quality::High,
            };
            let PlaybackSource::Stream(s) = p.open(&bare(id), q).await? else {
                return Err("not a stream".into());
            };
            println!("{:?} hint={:?} len={:?}", s.info, s.format_hint, s.reader.byte_len());
            let out = args.get(3).cloned();
            let mut reader = s.reader;
            let bytes = tokio::task::spawn_blocking(move || {
                let mut v = Vec::new();
                reader.read_to_end(&mut v).map(|_| v)
            })
            .await??;
            println!("downloaded {} bytes, head {:02x?}", bytes.len(), &bytes[..bytes.len().min(8)]);
            if let Some(path) = out {
                std::fs::write(&path, &bytes)?;
                println!("saved to {path}");
            }
        }
        Some("lyrics") => {
            let id = args.get(1).ok_or("track id?")?;
            match p.lyrics(&bare(id)).await? {
                Some(l) => {
                    println!("synced={} source={:?}", l.synced, l.source);
                    for line in l.lines.iter().take(20) {
                        println!("{:>7} {}", line.at_ms, line.text);
                    }
                }
                None => println!("no lyrics"),
            }
        }
        Some("wave") => {
            if !matches!(p.auth_state().await, AuthState::LoggedIn(_)) {
                println!("(not logged in)");
            }
            let first = p.wave_start().await?;
            print_tracks(&first);
            println!("--- next batch");
            print_tracks(&p.wave_next(&first).await?);
        }
        Some("likes") => print_tracks(&p.liked_tracks().await?),
        _ => println!("usage: ym_probe search|login|status|open|lyrics|wave|likes …"),
    }
    Ok(())
}
