//! Fictional demo catalogue: artists, albums, tracks, playlists and lyrics.
//! Every name here is invented.

use navo_core::{AlbumRef, ArtistRef, Lyrics, Playlist, ProviderKind, Track};

pub struct DemoAlbum {
    pub id: &'static str,
    pub title: &'static str,
    pub artist: &'static str,
    pub year: u32,
    /// (title, duration seconds)
    pub tracks: [(&'static str, u32); 4],
}

pub const ALBUMS: [DemoAlbum; 10] = [
    DemoAlbum {
        id: "a1",
        title: "Медленный свет",
        artist: "Лиловый час",
        year: 2024,
        tracks: [
            ("Стеклянный берег", 221),
            ("Полночный трамвай", 252),
            ("Тише воды", 198),
            ("Окна напротив", 240),
        ],
    },
    DemoAlbum {
        id: "a2",
        title: "Paper Satellites",
        artist: "Orla Fenn",
        year: 2023,
        tracks: [("Low Orbit", 203), ("Signal Fires", 236), ("Kerosene Sky", 189), ("Hollow Bells", 274)],
    },
    DemoAlbum {
        id: "a3",
        title: "Тёплый шум",
        artist: "Аэростат 9",
        year: 2025,
        tracks: [("Белый шум", 215), ("Невесомость", 264), ("Дальний свет", 231), ("Сигнал", 187)],
    },
    DemoAlbum {
        id: "a4",
        title: "Glasshouse",
        artist: "Nami Okoro",
        year: 2022,
        tracks: [("Citrine", 199), ("Slow Tide", 248), ("Glasshouse", 226), ("Undertow", 301)],
    },
    DemoAlbum {
        id: "a5",
        title: "Мелкая моторика",
        artist: "Квартира 42",
        year: 2021,
        tracks: [("Сквозняк", 176), ("Пятый этаж", 205), ("Батарейки", 192), ("Ключи под ковриком", 233)],
    },
    DemoAlbum {
        id: "a6",
        title: "Harbor Lights",
        artist: "The Kite Harbour",
        year: 2024,
        tracks: [("Lanterns", 244), ("Saltwater Hymn", 257), ("North Pier", 210), ("Afterglow", 268)],
    },
    DemoAlbum {
        id: "a7",
        title: "Сон в июле",
        artist: "Марта Эхо",
        year: 2025,
        tracks: [("Июльский дождь", 229), ("Мята", 184), ("Сон в июле", 262), ("Пыльца", 207)],
    },
    DemoAlbum {
        id: "a8",
        title: "Prism Weather",
        artist: "Sora Lune",
        year: 2023,
        tracks: [("Prism", 213), ("Cloud Atlas Room", 279), ("Velvet Static", 238), ("Blue Hour", 225)],
    },
    DemoAlbum {
        id: "a9",
        title: "Северное сияние",
        artist: "Полярный индекс",
        year: 2022,
        tracks: [("Магнитное поле", 246), ("Северное сияние", 291), ("Иней", 196), ("Ледокол", 222)],
    },
    DemoAlbum {
        id: "a10",
        title: "Night Garden",
        artist: "Ilse Morrow",
        year: 2025,
        tracks: [("Moth Song", 208), ("Night Garden", 254), ("Fern & Smoke", 231), ("Quiet Engine", 243)],
    },
];

/// Demo cover URL scheme understood by the art loader.
pub fn cover_url(album_id: &str) -> String {
    format!("demo://cover/{album_id}")
}

fn artist_id(name: &str) -> String {
    let mut h: u32 = 2166136261;
    for b in name.bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    format!("ar{h:08x}")
}

/// Which demo tracks have lyrics.
const LYRICS_TRACKS: [&str; 5] = ["a1-1", "a3-2", "a7-3", "a2-1", "a9-2"];

pub fn all_tracks(provider: ProviderKind) -> Vec<Track> {
    let mut out = Vec::with_capacity(40);
    for (ai, a) in ALBUMS.iter().enumerate() {
        for (ti, (title, secs)) in a.tracks.iter().enumerate() {
            let id = format!("{}-{}", a.id, ti);
            let has_lyrics = LYRICS_TRACKS.contains(&id.as_str());
            out.push(Track {
                provider,
                id: id.clone(),
                title: (*title).to_string(),
                version: if ai == 5 && ti == 3 { Some("Live".into()) } else { None },
                artists: vec![ArtistRef { id: artist_id(a.artist), name: a.artist.to_string() }],
                album: Some(AlbumRef { id: a.id.to_string(), title: a.title.to_string() }),
                duration_ms: *secs as u64 * 1000,
                cover_url: Some(cover_url(a.id)),
                explicit: false,
                available: true,
                liked: Some((ai * 4 + ti) % 3 != 2),
                has_lyrics,
                has_synced_lyrics: has_lyrics,
                extra: None,
            });
        }
    }
    out
}

/// Order of the "Любимое" list: a pleasant mix across albums.
pub fn liked(provider: ProviderKind) -> Vec<Track> {
    let all = all_tracks(provider);
    let mut idx: Vec<usize> = (0..all.len()).collect();
    // deterministic interleave: walk albums column-wise
    idx.sort_by_key(|i| ((i % 4) * 10 + (i / 4) * 7 % 10, *i));
    idx.into_iter().filter(|i| all[*i].liked == Some(true)).map(|i| all[i].clone()).collect()
}

pub fn playlists(provider: ProviderKind) -> Vec<Playlist> {
    let mk = |id: &str, title: &str, desc: &str, cover: &str, n: u32| Playlist {
        provider,
        id: id.to_string(),
        title: title.to_string(),
        owner: Some("Вы".into()),
        description: Some(desc.to_string()),
        cover_url: Some(cover_url(cover)),
        track_count: Some(n),
        tracks_available: true,
    };
    vec![
        mk("p1", "Утро без спешки", "Мягкое начало дня", "a7", 12),
        mk("p2", "Для работы", "Ничего лишнего", "a8", 16),
        mk("p3", "Ночная дорога", "Огни, асфальт, тишина", "a6", 10),
        mk("p4", "Зима ❄️🇫🇮", "Холодно и красиво", "a9", 9),
        mk("p5", "Открытия недели", "Свежее и неожиданное", "a3", 14),
    ]
}

pub fn playlist_tracks(provider: ProviderKind, id: &str) -> Vec<Track> {
    let all = all_tracks(provider);
    let n = all.len();
    let (start, step, count) = match id {
        "p1" => (24, 3, 12),
        "p2" => (28, 5, 16),
        "p3" => (20, 7, 10),
        "p4" => (32, 9, 9),
        _ => (8, 11, 14),
    };
    (0..count).map(|i| all[(start + i * step) % n].clone()).collect()
}

pub fn lyrics(track_id: &str) -> Option<Lyrics> {
    let lrc = match track_id {
        "a1-1" => LRC_TRAM,
        "a3-2" => LRC_FAR_LIGHT,
        "a7-3" => LRC_POLLEN,
        "a2-1" => LRC_SIGNAL_FIRES,
        "a9-2" => LRC_FROST,
        _ => return None,
    };
    Some(Lyrics::from_lrc(lrc, Some("navo demo")))
}

const LRC_TRAM: &str = "\
[00:04.00]Полночный трамвай идёт по кругу
[00:09.50]В окнах плывут чужие огни
[00:15.00]Мы держим молчание, как друг друга
[00:20.50]И город считает наши шаги
[00:27.00]
[00:29.00]Остановка «Набережная»
[00:34.00]Ветер приносит запах реки
[00:39.50]Ты говоришь — ещё немного
[00:45.00]И мы растворимся в свете строки
[00:52.00]
[00:54.00]Полночный трамвай, не спеши
[00:59.50]Дай нам доехать до тишины
[01:05.00]Пусть провода гудят в темноте
[01:10.50]Как будто они тоже влюблены
[01:17.00]
[01:19.00]Кондуктор спит, и билеты не нужны
[01:24.50]Мы пассажиры этой длинной весны
[01:30.00]Полночный трамвай идёт по кругу
[01:35.50]А мы никуда не спешим
";

const LRC_FAR_LIGHT: &str = "\
[00:03.00]Включи дальний свет
[00:08.00]Дорога длиннее, чем кажется
[00:13.50]Сосны стоят, как вопросы
[00:19.00]На которые ответа нет
[00:25.00]
[00:27.00]Включи дальний свет
[00:32.00]Пусть ночь отступит на шаг
[00:37.50]Мы едем туда, где рассвет
[00:43.00]Ещё не придумал, как
[00:49.00]
[00:51.00]Радио ловит обрывки песен
[00:56.50]Ты подпеваешь не в такт
[01:02.00]И этот мир невозможно тесен
[01:07.50]И невозможно прост
";

const LRC_POLLEN: &str = "\
[00:05.00]Пыльца на ладонях
[00:10.00]Солнце в волосах
[00:15.00]Мы ничего не помним
[00:20.00]Кроме этого лета
[00:26.00]
[00:28.00]Пыльца на ладонях
[00:33.00]Небо на часах
[00:38.00]Время не догонит
[00:43.00]Тех, кто живёт без ответа
";

const LRC_SIGNAL_FIRES: &str = "\
[00:06.00]We lit the signal fires on the hill
[00:12.00]Counting every spark until
[00:18.00]The valley answered back in light
[00:24.00]And no one had to sleep tonight
[00:31.00]
[00:33.00]Hold the line, hold the flame
[00:39.00]Every ember knows your name
[00:45.00]If the wind should come for us
[00:51.00]We will burn and we will trust
";

const LRC_FROST: &str = "\
[00:04.00]Над крышами — зелёный шёлк
[00:10.00]Небо шепчет на чужом языке
[00:16.00]Мороз рисует на стекле
[00:22.00]Карту, которой нет нигде
[00:29.00]
[00:31.00]Северное сияние
[00:37.00]Тихое, как обещание
[00:43.00]Мы стоим и не дышим
[00:49.00]Чтобы его не спугнуть
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_shape() {
        let all = all_tracks(ProviderKind::Demo);
        assert_eq!(all.len(), 40);
        assert!(liked(ProviderKind::Demo).len() >= 20);
        for p in playlists(ProviderKind::Demo) {
            assert_eq!(playlist_tracks(ProviderKind::Demo, &p.id).len() as u32, p.track_count.unwrap_or(0));
        }
        for id in LYRICS_TRACKS {
            let l = lyrics(id).expect("lyrics");
            assert!(l.synced && l.lines.len() > 6);
        }
    }
}
