//! Scene tests on deterministic demo frames.

use navo_core::config::{Density, UiTheme};
use navo_tui::{Scene, SnapshotOptions, SvgOptions, buffer_to_svg, render_snapshot, render_snapshot_with};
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
    for s in ["navo", "Яндекс", "Spotify", "моя волна", "любимое", "плейлисты", "очередь", "название", "FLAC"]
    {
        assert!(has(&b, s), "missing {s:?}\n{}", text(&b));
    }
    assert!(has(&b, "треков") || has(&b, "трека"), "track count");
    // keycap hints and the HUD frame
    assert!(has(&b, "[space] пауза"), "{}", text(&b));
    assert!(has(&b, "┤ любимое"), "view title set into the top line\n{}", text(&b));
}

#[test]
fn search_lists_groups() {
    let b = render_snapshot(Scene::Search, 120, 36);
    assert!(has(&b, "свет"));
    assert!(has(&b, "// треки"));
    assert!(has(&b, "// альбомы"));
}

#[test]
fn lyrics_highlight_current_line() {
    let b = render_snapshot(Scene::Lyrics, 120, 36);
    assert!(has(&b, "текст"));
    assert!(has(&b, "Ты говоришь — ещё немного"), "{}", text(&b));
}

#[test]
fn now_playing_is_fullscreen() {
    let b = render_snapshot(Scene::NowPlaying, 120, 36);
    assert!(has(&b, "сейчас играет"));
    assert!(has(&b, "Аэростат 9"), "{}", text(&b));
    assert!(!has(&b, "плейлисты"), "sidebar hidden");
}

#[test]
fn login_shows_code_and_instructions() {
    let b = render_snapshot(Scene::Login, 120, 36);
    assert!(has(&b, "ya.ru/device"), "{}", text(&b));
    assert!(has(&b, "введите код"));
    assert!(has(&b, "[esc]"));
}

#[test]
fn wave_queue_help_and_boot() {
    assert!(has(&render_snapshot(Scene::Wave, 120, 36), "моя волна"));
    let q = render_snapshot(Scene::Queue, 120, 36);
    assert!(has(&q, "Ночная дорога"));
    let h = render_snapshot(Scene::Help, 120, 36);
    assert!(has(&h, "клавиши"));
    assert!(has(&h, "навигация"));
    let b = render_snapshot(Scene::Boot, 120, 36);
    assert!(has(&b, "> audio"), "{}", text(&b));
    assert!(has(&b, "Realtek"), "{}", text(&b));
    assert!(has(&b, "> yandex"), "{}", text(&b));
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
    assert!(!has(&b, "плейлисты"));
    assert!(has(&b, "любимое"));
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

/// Characters Windows Terminal draws with its text font. Anything else (in
/// particular everything the colour emoji font would take) fails the test.
fn safe_char(c: char) -> bool {
    let cp = c as u32;
    c.is_ascii()
        || (0x00A0..=0x024F).contains(&cp) // Latin-1 supplement + Latin Extended-A/B
        || (0x0400..=0x04FF).contains(&cp) // Cyrillic
        || (0x2000..=0x206F).contains(&cp) // general punctuation (… — « » thin space)
        || (0x2190..=0x21FF).contains(&cp) // arrows
        || (0x2500..=0x257F).contains(&cp) // box drawing
        || (0x2580..=0x259F).contains(&cp) // block elements
        || (0x1FB00..=0x1FB3B).contains(&cp) // legacy computing sextants
        || (0x2800..=0x28FF).contains(&cp) // braille
        || "▶◀■●○♥♡♪⇄↻⌕·…«»•≈≡◆".contains(c) // the last three are the sidebar's small icons
}

#[test]
fn every_scene_uses_only_text_font_symbols() {
    let variants = [
        SnapshotOptions { theme: UiTheme::Neon, density: Density::Comfortable, ..Default::default() },
        SnapshotOptions { theme: UiTheme::Neon, density: Density::Compact, ..Default::default() },
        SnapshotOptions { theme: UiTheme::Calm, density: Density::Comfortable, ..Default::default() },
    ];
    for (scene, opts) in Scene::ALL.iter().flat_map(|s| variants.iter().map(move |o| (*s, *o))) {
        for (w, h) in [(120, 36), (100, 30), (80, 24), (60, 18)] {
            let b = render_snapshot_with(scene, w, h, opts);
            for y in 0..h {
                for x in 0..w {
                    let sym = b.cell((x, y)).map_or("", |c| c.symbol());
                    for c in sym.chars() {
                        assert!(
                            safe_char(c),
                            "{scene:?} {opts:?} {w}x{h} at ({x},{y}): {c:?} U+{:04X} is not in the safe set",
                            c as u32
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn flags_and_emoji_in_names_are_dropped_cleanly() {
    // the demo playlist "Зима ❄️🇫🇮" appears in the sidebar without its emoji / flag
    let b = render_snapshot(Scene::Home, 120, 36);
    let t = text(&b);
    assert!(t.contains("Зима"), "{t}");
    assert!(!t.contains('❄') && !t.contains('🇫'), "{t}");
}
