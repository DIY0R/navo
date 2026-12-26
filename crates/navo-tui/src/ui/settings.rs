//! The «настройки» screen: a list of rows, ←/→ (or Enter) changes a value,
//! every change applies at once and is written to `config.toml`. The theme
//! row previews the pack on the whole UI; a gallery of every pack with its
//! swatches sits below it and is clickable.
//!
//! ```text
//!  // оформление
//! ▌ тема                    ‹ Неон ›        Aa████
//!   акцент из обложки         вкл
//!   прозрачный фон            —              на светлой теме фон всегда сплошной
//!   …
//!  // тёмные темы                 // светлые темы
//! ▌ Aa████  Неон        neon        Aa████  Бумага      paper
//!   Aa████  Спокойная   calm        Aa████  День        day
//! ```

use super::widgets::{self, bold, cell, fg, put, put_right};
use super::{sel_strength, sync_list};
use crate::app::{App, Hit, Pane, Setting};
use crate::text;
use crate::theme::Palette;
use navo_core::config::UiTheme;
use navo_core::tr;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

/// Width of a swatch: `Aa` on the pack's page plus four chips.
const SWATCH_W: u16 = 6;
/// Column of the value, relative to the row's label.
const VALUE_COL: u16 = 24;

enum Row {
    Header(&'static str),
    Item(usize),
    Gap,
}

/// `Aa` set in the pack's own page colours, then chips of its accent,
/// secondary, ok and warn colours. Returns the x after the swatch.
pub fn swatch(buf: &mut Buffer, x: u16, y: u16, pal: &Palette) -> u16 {
    let st = Style::new().fg(pal.text.color()).bg(pal.bg_solid.color()).add_modifier(Modifier::BOLD);
    put(buf, x, y, "Aa", 2, st);
    for (i, c) in [pal.accent, pal.secondary, pal.ok, pal.warn].into_iter().enumerate() {
        cell(buf, x + 2 + i as u16, y, '█', c);
    }
    x + SWATCH_W
}

/// The rows with their section headers, in navigation order.
fn rows() -> Vec<Row> {
    let mut v = Vec::with_capacity(Setting::ALL.len() + 4);
    let mut group = None;
    for (i, s) in Setting::ALL.iter().enumerate() {
        if group != Some(s.group()) {
            if group.is_some() {
                v.push(Row::Gap);
            }
            v.push(Row::Header(s.group()));
            group = Some(s.group());
        }
        v.push(Row::Item(i));
    }
    v
}

pub fn draw(app: &mut App, buf: &mut Buffer, main: Rect) {
    let p = app.theme.pal;
    super::view_title(
        app,
        buf,
        main,
        tr!("настройки", "settings", "sozlamalar"),
        tr!("сохраняются сразу", "saved at once", "darhol saqlanadi"),
    );
    let r = Rect::new(main.x + 3, main.y + 1, main.width.saturating_sub(6), main.height.saturating_sub(1));
    if r.width < 30 || r.height < 4 {
        return;
    }
    let rows = rows();
    let n = Setting::ALL.len();
    let ls = sync_list(app, n, n);
    let focus = app.focus == Pane::Main;
    let t = app.t;
    let label_x = r.x + 2;
    let value_x = label_x + VALUE_COL;
    let mut y = r.y;
    for row in &rows {
        if y >= r.bottom() {
            break;
        }
        match row {
            Row::Gap => {}
            Row::Header(l) => {
                widgets::section(buf, r.x, y, r.width, l, &app.theme);
            }
            Row::Item(i) => {
                let s = Setting::ALL[*i];
                let strength = sel_strength(&ls, *i, t);
                if strength > 0.02 {
                    let k = if focus { strength } else { strength * 0.45 };
                    widgets::selection(
                        buf,
                        Rect::new(r.x.saturating_sub(1), y, r.width + 2, 1),
                        k,
                        focus,
                        &app.theme,
                    );
                }
                let selected = focus && *i == ls.sel;
                let enabled = app.setting_enabled(s);
                let (value, note) = app.setting_value(s);
                let label_st = if selected {
                    bold(p.text)
                } else if enabled {
                    fg(p.muted)
                } else {
                    fg(p.faint)
                };
                put(buf, label_x, y, s.label(), VALUE_COL - 2, label_st);
                // value with arrows on the cursor row: `‹ value ›`
                let vw = text::width(&value) as u16;
                let value_st = if !enabled {
                    fg(p.faint)
                } else if selected {
                    bold(p.text)
                } else {
                    fg(p.text)
                };
                let mut x = value_x;
                if selected && enabled {
                    x = put(buf, x, y, "‹", 1, fg(p.faint)) + 1;
                } else {
                    x += 2;
                }
                x = put(buf, x, y, &value, r.right().saturating_sub(x), value_st);
                if selected && enabled {
                    x = put(buf, x + 1, y, "›", 1, fg(p.faint));
                }
                let _ = vw;
                // the current pack's swatch next to its name; a note where a row does not apply
                let mut nx = value_x + 2 + 14;
                if s == Setting::Theme {
                    let pal = app.theme.pal;
                    nx = swatch(buf, nx.max(x + 3), y, &pal) + 2;
                }
                if let Some(note) = note
                    && nx + 8 < r.right()
                {
                    put(buf, nx.max(x + 3), y, note, r.right().saturating_sub(nx.max(x + 3)), fg(p.faint));
                }
                app.hits.push((Rect::new(r.x, y, r.width, 1), Hit::Row(*i)));
            }
        }
        y += 1;
    }

    // the gallery: dark packs in one column, light packs in the other
    // (one under the other when the pane is narrow)
    let dark: Vec<(usize, UiTheme)> =
        UiTheme::ALL.iter().copied().enumerate().filter(|(_, k)| !k.is_light()).collect();
    let light: Vec<(usize, UiTheme)> =
        UiTheme::ALL.iter().copied().enumerate().filter(|(_, k)| k.is_light()).collect();
    let two_cols = r.width >= 68;
    let gallery_rows = if two_cols {
        1 + dark.len().max(light.len()) as u16
    } else {
        2 + dark.len() as u16 + 1 + light.len() as u16
    };
    let need = 1 + gallery_rows;
    let hint_room = u16::from(r.bottom() > y + need + 2);
    if y + need + hint_room <= r.bottom() {
        y += 1;
        let col_w = if two_cols { r.width / 2 } else { r.width };
        let current = app.config.ui.theme;
        let gallery =
            |app: &mut App, buf: &mut Buffer, x0: u16, y0: u16, title: &str, packs: &[(usize, UiTheme)]| {
                widgets::section(buf, x0, y0, col_w, title, &app.theme);
                for (row, (i, kind)) in packs.iter().enumerate() {
                    let gy = y0 + 1 + row as u16;
                    if gy >= r.bottom() {
                        break;
                    }
                    let pal = Palette::for_theme(*kind);
                    let is_cur = *kind == current;
                    if is_cur {
                        cell(buf, x0, gy, '▌', app.theme.accent);
                    }
                    let x = swatch(buf, x0 + 2, gy, &pal);
                    let name_st = if is_cur { bold(p.text) } else { fg(p.muted) };
                    let x = put(buf, x + 2, gy, pal.title(), 12, name_st);
                    let id_x = (x0 + 2 + SWATCH_W + 2 + 12).max(x + 2);
                    put(buf, id_x, gy, kind.id(), (x0 + col_w).saturating_sub(id_x + 1), fg(p.faint));
                    app.hits.push((Rect::new(x0, gy, col_w.saturating_sub(1), 1), Hit::Pack(*i)));
                }
            };
        if two_cols {
            gallery(app, buf, r.x, y, tr!("тёмные темы", "dark themes", "qoronği mavzular"), &dark);
            gallery(app, buf, r.x + col_w, y, tr!("светлые темы", "light themes", "oçiq mavzular"), &light);
        } else {
            gallery(app, buf, r.x, y, tr!("тёмные темы", "dark themes", "qoronği mavzular"), &dark);
            gallery(
                app,
                buf,
                r.x,
                y + 2 + dark.len() as u16,
                tr!("светлые темы", "light themes", "oçiq mavzular"),
                &light,
            );
        }
        y += gallery_rows;
    }

    // key hints at the bottom
    if y + 1 < r.bottom() {
        let hy = r.bottom() - 1;
        let mut cx = r.x;
        for (k, l) in [
            ("← →", tr!("изменить", "change", "özgartiriş")),
            ("enter", tr!("дальше", "next", "keyingi")),
            ("esc", tr!("закрыть", "close", "yopiş")),
        ] {
            if cx + widgets::keycap_width(k, l) > r.right() {
                break;
            }
            cx = widgets::keycap(buf, cx, hy, r.right(), k, l, &app.theme) + 3;
        }
        let file = "config.toml";
        if cx + 14 <= r.right() {
            put_right(buf, r.right(), hy, file, fg(p.line.mix(p.faint, 0.8)));
        }
    }
}
