//! The `?` overlay: keys grouped by purpose.

use super::widgets::{self, bold, fg, put};
use crate::app::App;
use crate::text;
use crate::theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

const PLAYBACK: &[(&str, &str)] = &[
    ("Space", "пауза и воспроизведение"),
    ("n  p", "следующий и предыдущий"),
    ("←  →", "перемотка на 5 с"),
    ("Shift ←  →", "перемотка на 30 с"),
    ("+  −", "громкость"),
    ("s", "перемешать"),
    ("r", "повтор"),
    ("l", "нравится"),
];
const NAVIGATION: &[(&str, &str)] = &[
    ("j  k  ↑  ↓", "вверх и вниз"),
    ("g  G", "в начало и в конец"),
    ("Enter", "играть или открыть"),
    ("Tab", "сменить панель"),
    ("1 – 5", "разделы"),
    ("/", "поиск"),
    ("Esc", "назад"),
];
const VIEW: &[(&str, &str)] =
    &[("f", "сейчас играет"), ("t", "текст песни"), ("v", "стиль визуализатора"), ("a", "режим обложек")];
const ACCOUNT: &[(&str, &str)] = &[("P", "сменить сервис"), ("L", "войти или выйти"), ("q", "выход")];

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let w = 80u16.min(area.width.saturating_sub(4));
    let h = 21u16.min(area.height.saturating_sub(2));
    let r = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h);
    widgets::card(buf, r, &app.theme);
    let x = r.x + 4;
    put(buf, x, r.y + 1, "Клавиши", 20, bold(theme::FG));
    let col_w = (r.width.saturating_sub(8)) / 2;
    let left = [("Воспроизведение", PLAYBACK), ("Вид", VIEW)];
    let right = [("Навигация", NAVIGATION), ("Аккаунт", ACCOUNT)];
    for (ci, groups) in [left, right].iter().enumerate() {
        let gx = x + ci as u16 * (col_w + 2);
        let mut y = r.y + 3;
        for (title, keys) in groups.iter() {
            if y >= r.bottom() - 1 {
                break;
            }
            put(buf, gx, y, title, col_w, fg(theme::MUTED));
            y += 1;
            for (k, l) in keys.iter() {
                if y >= r.bottom() - 1 {
                    break;
                }
                put(buf, gx, y, k, 12, fg(theme::FG));
                put(buf, gx + 13, y, l, col_w.saturating_sub(13), fg(theme::FAINT));
                y += 1;
            }
            y += 1;
        }
    }
    let close = "Любая клавиша — закрыть";
    let cw = text::width(close) as u16;
    put(buf, r.right().saturating_sub(cw + 4), r.y + 1, close, cw, fg(theme::FAINT));
}
