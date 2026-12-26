//! The `?` overlay: keys grouped by purpose.

use super::widgets::{self, bold, fg, put};
use crate::app::App;
use crate::text;
use navo_core::tr;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

/// A key and what it does, in Russian, English and Uzbek.
type Key = (&'static str, [&'static str; 3]);

// descriptions fit 23 columns: the card is 84 wide
const PLAYBACK: &[Key] = &[
    ("space", ["пауза и воспроизведение", "pause and play", "pauza va davom ettiriş"]),
    ("n p", ["следующий и предыдущий", "next and previous", "keyingi va oldingi"]),
    ("← →", ["перемотка на 5 с", "seek 5 s", "5 soniya siljitiş"]),
    ("[ ] shift ←→", ["перемотка на 30 с", "seek 30 s", "30 soniya siljitiş"]),
    ("+ -", ["громкость", "volume", "ovoz balandligi"]),
    ("s", ["перемешать", "shuffle", "aralaştiriş"]),
    ("r", ["повтор", "repeat", "takrorlaş"]),
    ("l", ["нравится", "like", "yoqtiriş"]),
];
const NAVIGATION: &[Key] = &[
    ("j k ↑ ↓", ["вверх и вниз", "up and down", "yuqoriga va pastga"]),
    ("g G", ["в начало и в конец", "to the top and bottom", "boşiga va oxiriga"]),
    ("enter", ["играть или открыть", "play or open", "ijro etiş yoki oçiş"]),
    ("tab", ["сменить панель", "switch pane", "panelni almaştiriş"]),
    ("1 – 5", ["разделы", "sections", "bölimlar"]),
    ("ctrl d u", ["страница вниз и вверх", "page down and up", "sahifa pastga va tepaga"]),
    ("/", ["поиск", "search", "qidiruv"]),
    ("esc", ["назад", "back", "orqaga"]),
];
const VIEW: &[Key] = &[
    ("f", ["сейчас играет", "now playing", "hozir ijroda"]),
    ("t", ["текст песни", "lyrics", "qöşiq matni"]),
    ("v", ["стиль визуализатора", "visualizer style", "vizualizator turi"]),
    ("a", ["режим обложек", "cover mode", "muqovalar rejimi"]),
    ("d", ["плотность списка", "list density", "röyxat zichligi"]),
    ("o", ["настройки", "settings", "sozlamalar"]),
];
const ACCOUNT: &[Key] = &[
    ("P", ["сменить сервис", "switch service", "servisni almaştiriş"]),
    ("L", ["войти или выйти", "sign in or out", "kiriş yoki çiqiş"]),
    ("q", ["выход", "quit", "çiqiş"]),
];

fn pick(t: &[&'static str; 3]) -> &'static str {
    tr!(t[0], t[1], t[2])
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let p = app.theme.pal;
    let w = 84u16.min(area.width.saturating_sub(4));
    let h = 22u16.min(area.height.saturating_sub(2));
    let r = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h);
    widgets::card(buf, r, &app.theme);
    let x = r.x + 4;
    put(buf, x, r.y + 1, tr!("// клавиши", "// keys", "// tugmalar"), 20, bold(p.text));
    let col_w = (r.width.saturating_sub(8)) / 2;
    let left =
        [(tr!("воспроизведение", "playback", "ijro"), PLAYBACK), (tr!("вид", "view", "köriniş"), VIEW)];
    let right = [
        (tr!("навигация", "navigation", "navigatsiya"), NAVIGATION),
        (tr!("аккаунт", "account", "akkaunt"), ACCOUNT),
    ];
    let key_w = 12u16;
    for (ci, groups) in [left, right].iter().enumerate() {
        let gx = x + ci as u16 * (col_w + 2);
        let mut y = r.y + 3;
        for (title, keys) in groups.iter() {
            if y >= r.bottom() - 1 {
                break;
            }
            widgets::section(buf, gx, y, col_w, title, &app.theme);
            y += 1;
            for (k, l) in keys.iter() {
                let l = pick(l);
                if y >= r.bottom() - 1 {
                    break;
                }
                let kx = put(buf, gx, y, "[", 1, fg(p.faint));
                let kx = put(buf, kx, y, k, key_w, fg(p.ink));
                put(buf, kx, y, "]", 1, fg(p.faint));
                put(buf, gx + key_w + 3, y, l, col_w.saturating_sub(key_w + 3), fg(p.muted));
                y += 1;
            }
            y += 1;
        }
    }
    let close = tr!("любая клавиша — закрыть", "any key — close", "istalgan tugma — yopiş");
    let cw = text::width(close) as u16;
    put(buf, r.right().saturating_sub(cw + 4), r.y + 1, close, cw, fg(p.faint));
}
