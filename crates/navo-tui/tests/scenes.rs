//! Scene tests on deterministic demo frames.

use navo_tui::{Scene, SvgOptions, buffer_to_svg, render_snapshot};
use ratatui::buffer::Buffer;

fn text(buf: &Buffer) -> String {
    let mut s = String::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            s.push_str(buf.cell((x, y)).map_or(" ", |c| c.symbol()));
        }
        s.push('\n');
    }
    s
}

fn has(buf: &Buffer, needle: &str) -> bool {
    text(buf).contains(needle)
}

#[test]
fn home_shows_library_and_player() {
    let b = render_snapshot(Scene::Home, 120, 36);
    for s in ["navo", "Яндекс", "Spotify", "Моя волна", "Любимое", "Плейлисты", "Очередь", "Название", "FLAC"]
    {
        assert!(has(&b, s), "missing {s:?}\n{}", text(&b));
    }
    assert!(has(&b, "треков") || has(&b, "трека"), "track count");
}

#[test]
fn search_lists_groups() {
    let b = render_snapshot(Scene::Search, 120, 36);
    assert!(has(&b, "свет"));
    assert!(has(&b, "Треки"));
    assert!(has(&b, "Альбомы"));
}

#[test]
fn lyrics_highlight_current_line() {
    let b = render_snapshot(Scene::Lyrics, 120, 36);
    assert!(has(&b, "Текст"));
    assert!(has(&b, "Ты говоришь — ещё немного"), "{}", text(&b));
}

#[test]
fn now_playing_is_fullscreen() {
    let b = render_snapshot(Scene::NowPlaying, 120, 36);
    assert!(has(&b, "Сейчас играет"));
    assert!(has(&b, "Дальний свет"));
    assert!(!has(&b, "Плейлисты"), "sidebar hidden");
}

#[test]
fn login_shows_code_and_instructions() {
    let b = render_snapshot(Scene::Login, 120, 36);
    assert!(has(&b, "ya.ru/device"), "{}", text(&b));
    assert!(has(&b, "введите код"));
    assert!(has(&b, "Esc"));
}

#[test]
fn wave_queue_and_help() {
    assert!(has(&render_snapshot(Scene::Wave, 120, 36), "Моя волна"));
    let q = render_snapshot(Scene::Queue, 120, 36);
    assert!(has(&q, "Ночная дорога"));
    let h = render_snapshot(Scene::Help, 120, 36);
    assert!(has(&h, "Клавиши"));
    assert!(has(&h, "Навигация"));
}

#[test]
fn no_panic_at_extreme_sizes() {
    for scene in Scene::ALL {
        for (w, h) in [(40, 12), (60, 18), (80, 24), (100, 30), (240, 70), (20, 5), (1, 1)] {
            let b = render_snapshot(scene, w, h);
            assert_eq!(b.area.width, w);
        }
    }
}

#[test]
fn small_terminal_hides_sidebar() {
    let b = render_snapshot(Scene::Home, 70, 20);
    assert!(!has(&b, "Плейлисты"));
    assert!(has(&b, "Любимое"));
}

#[test]
fn snapshots_are_deterministic() {
    for scene in Scene::ALL {
        assert_eq!(render_snapshot(scene, 100, 30), render_snapshot(scene, 100, 30));
    }
}

#[test]
fn svg_export_of_every_scene() {
    for scene in Scene::ALL {
        let svg = buffer_to_svg(&render_snapshot(scene, 120, 36), &SvgOptions::default());
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains("Cascadia Code"));
        assert!(svg.len() > 10_000, "{scene:?} svg too small");
    }
}

#[test]
fn scene_ids_roundtrip() {
    for scene in Scene::ALL {
        assert_eq!(scene.id().parse::<Scene>(), Ok(scene));
    }
    assert!("nope".parse::<Scene>().is_err());
}
