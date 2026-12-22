//! The `?` overlay: keys grouped by purpose.

use super::widgets::{self, bold, fg, put};
use crate::app::App;
use crate::text;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

const PLAYBACK: &[(&str, &str)] = &[
    ("space", "пауза и воспроизведение"),
    ("n p", "следующий и предыдущий"),
    ("← →", "перемотка на 5 с"),
    ("[ ] shift ←→", "перемотка на 30 с"),
    ("+ -", "громкость"),
    ("s", "перемешать"),
    ("r", "повтор"),
    ("l", "нравится"),
];
const NAVIGATION: &[(&str, &str)] = &[
    ("j k ↑ ↓", "вверх и вниз"),
    ("g G", "в начало и в конец"),
    ("enter", "играть или открыть"),
    ("tab", "сменить панель"),
    ("1 – 5", "разделы"),
    ("ctrl d u", "страница вниз и вверх"),
    ("/", "поиск"),
    ("esc", "назад"),
];
const VIEW: &[(&str, &str)] = &[
    ("f", "сейчас играет"),
    ("t", "текст песни"),
    ("v", "стиль визуализатора"),
    ("a", "режим обложек"),
    ("d", "плотность списка"),
    ("o", "настройки"),
];
const ACCOUNT: &[(&str, &str)] = &[("P", "сменить сервис"), ("L", "войти или выйти"), ("q", "выход")];

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let p = app.theme.pal;
    let w = 84u16.min(area.width.saturating_sub(4));
    let h = 22u16.min(area.height.saturating_sub(2));
    let r = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h);
    widgets::card(buf, r, &app.theme);
    let x = r.x + 4;
    put(buf, x, r.y + 1, "// клавиши", 20, bold(p.text));
    let col_w = (r.width.saturating_sub(8)) / 2;
    let left = [("воспроизведение", PLAYBACK), ("вид", VIEW)];
    let right = [("навигация", NAVIGATION), ("аккаунт", ACCOUNT)];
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
    let close = "любая клавиша — закрыть";
    let cw = text::width(close) as u16;
    put(buf, r.right().saturating_sub(cw + 4), r.y + 1, close, cw, fg(p.faint));
}
