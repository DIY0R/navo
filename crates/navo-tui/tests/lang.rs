//! The interface language is process-wide, so everything that switches it
//! lives in this file: its own test process, one test function.

use navo_core::config::Language;
use navo_tui::{Scene, render_snapshot};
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

#[test]
fn scenes_follow_the_interface_language() {
    let checks: [(Language, &[(Scene, &str)]); 3] = [
        (
            Language::En,
            &[
                (Scene::Home, "my wave"),
                (Scene::Home, "┤ liked · 27 tracks"),
                (Scene::Home, "[space] pause"),
                (Scene::Settings, "interface language"),
                (Scene::Settings, "// appearance"),
                (Scene::Settings, "transparent background"),
                (Scene::Help, "pause and play"),
                (Scene::Login, "open ya.ru/device on your phone and enter the code"),
                (Scene::Boot, "any key — skip"),
                (Scene::Wave, "an endless stream of music"),
                (Scene::NowPlaying, "// now playing"),
            ],
        ),
        (
            Language::Uz,
            &[
                (Scene::Home, "tölqinim"),
                (Scene::Home, "┤ sevimlilar · 27 trek"),
                (Scene::Home, "[space] pauza"),
                (Scene::Settings, "interfeys tili"),
                (Scene::Settings, "// köriniş"),
                (Scene::Help, "pauza va davom ettiriş"),
                (Scene::Login, "telefonda ya.ru/device ni oçing va kodni kiriting"),
                (Scene::Boot, "istalgan tugma — ötkazib yuboriş"),
            ],
        ),
        (
            Language::Ru,
            &[
                (Scene::Home, "моя волна"),
                (Scene::Settings, "язык интерфейса"),
                (Scene::Help, "пауза и воспроизведение"),
            ],
        ),
    ];
    for (lang, want) in checks {
        navo_core::i18n::set(lang);
        for (scene, needle) in want {
            let b = render_snapshot(*scene, 120, 36);
            assert!(text(&b).contains(needle), "{lang:?} {scene:?}: missing {needle:?}\n{}", text(&b));
        }
        // the section is findable in any language
        assert!(text(&render_snapshot(Scene::Settings, 120, 36)).contains("язык · language · til"));
        for scene in Scene::ALL {
            for (w, h) in [(60, 18), (80, 24), (200, 60)] {
                let _ = render_snapshot(scene, w, h);
            }
        }
    }
    navo_core::i18n::set(Language::Ru);
}
