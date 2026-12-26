//! Login screens: logged-out card, device code (big code + QR), browser
//! redirect, and the setup form.

use super::bigfont;
use super::qr::Qr;
use super::widgets::{self, bold, fg, put, spans};
use crate::app::{App, LoginUi};
use crate::glyphs::{self, Size};
use crate::text;
use crate::theme::{Rgb, Theme};
use navo_core::{AuthState, LoginFlow, ProviderKind, format_duration};
use navo_core::{tr, trf};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use std::time::Duration;

fn centered_lines(buf: &mut Buffer, r: Rect, lines: &[Vec<(&str, Style)>]) -> u16 {
    let h = lines.len() as u16;
    let y0 = r.y + r.height.saturating_sub(h) / 2;
    for (i, parts) in lines.iter().enumerate() {
        let w = widgets::spans_width(parts);
        let x = r.x + r.width.saturating_sub(w) / 2;
        spans(buf, x, y0 + i as u16, r.right(), parts);
    }
    y0
}

/// Large brand mark centred above `y`, when there is room. Returns the rows used.
fn brand_mark(buf: &mut Buffer, r: Rect, y: u16, kind: ProviderKind, th: &Theme) -> u16 {
    let sp = glyphs::brand_on(kind, Size::Large, th.pal.light);
    if y < r.y + sp.h() + 1 {
        return 0;
    }
    let x = r.x + r.width.saturating_sub(sp.w()) / 2;
    widgets::sprite(buf, x, y - sp.h() - 1, sp, th.pal.text);
    sp.h() + 1
}

pub fn draw(app: &mut App, buf: &mut Buffer, main: Rect) {
    let p = app.theme.pal;
    let i = app.active;
    let kind = app.providers[i].kind;
    let name = kind.name();
    let spin = widgets::spinner(app.t);
    super::view_title(app, buf, main, tr!("вход", "sign in", "kiriş"), name);
    let r = Rect::new(main.x + 2, main.y + 1, main.width.saturating_sub(4), main.height.saturating_sub(2));
    let text_icons = app.text_icons();
    let brand = kind.brand_rgb();
    let brand = Rgb(brand[0], brand[1], brand[2]);
    let dot = app.icons.dot;
    let head: Vec<(&str, Style)> = if text_icons {
        vec![(dot, fg(brand)), (" ", fg(p.text)), (name, bold(p.text))]
    } else {
        vec![(name, bold(p.text))]
    };

    match &app.providers[i].login {
        LoginUi::Flow {
            flow: LoginFlow::DeviceCode { user_code, verification_url, qr_url, expires_in, .. },
            started,
            ..
        } => {
            let left = (expires_in.as_secs_f64() - (app.t - started)).max(0.0);
            let mark = (!text_icons).then_some(kind);
            device_code(buf, r, name, user_code, verification_url, qr_url, left, spin, &app.theme, mark);
        }
        LoginUi::Flow { flow: LoginFlow::Browser { url, hint }, .. } => {
            let url_s = text::truncate(url, r.width.saturating_sub(4) as usize);
            let hint_s = hint.clone().unwrap_or_else(|| {
                tr!(
                    "войдите и разрешите доступ — navo продолжит сам",
                    "sign in and allow access — navo carries on by itself",
                    "kiring va ruxsat bering — navo özi davom etadi"
                )
                .into()
            });
            let lines = vec![
                head.clone(),
                vec![],
                vec![(
                    tr!(
                        "откройте ссылку в браузере",
                        "open the link in your browser",
                        "havolani brauzerda oçing"
                    ),
                    fg(p.muted),
                )],
                vec![],
                vec![(url_s.as_ref(), fg(app.theme.accent))],
                vec![],
                vec![(hint_s.as_str(), fg(p.faint))],
                vec![],
                vec![
                    (spin, fg(p.faint)),
                    (
                        tr!(" ждём подтверждения", " waiting for confirmation", " tasdiq kutilmoqda"),
                        fg(p.faint),
                    ),
                ],
                vec![],
                vec![
                    ("[", fg(p.faint)),
                    ("esc", fg(p.muted)),
                    (tr!("] отмена", "] cancel", "] bekor qiliş"), fg(p.faint)),
                ],
            ];
            let y0 = centered_lines(buf, r, &lines);
            if !text_icons {
                brand_mark(buf, r, y0, kind, &app.theme);
            }
        }
        LoginUi::Starting => {
            centered_lines(
                buf,
                r,
                &[vec![
                    (spin, fg(p.faint)),
                    (tr!(" готовим вход", " preparing sign-in", " kiriş tayyorlanmoqda"), fg(p.faint)),
                ]],
            );
        }
        LoginUi::Setup { fields, values, focus, message } => {
            let (fields, values, focus, message) = (fields.clone(), values.clone(), *focus, message.clone());
            setup_form(app, buf, r, name, &fields, &values, focus, &message);
        }
        LoginUi::Failed(e) => {
            let e = e.clone();
            let lines = vec![
                head.clone(),
                vec![],
                vec![
                    (tr!("не получилось войти: ", "could not sign in: ", "kirib bölmadi: "), fg(p.muted)),
                    (e.as_str(), fg(p.text)),
                ],
                vec![],
                vec![
                    ("[", fg(p.faint)),
                    ("enter", fg(p.muted)),
                    (tr!("] попробовать снова", "] try again", "] qayta urinib köriş"), fg(p.faint)),
                ],
            ];
            let y0 = centered_lines(buf, r, &lines);
            if !text_icons {
                brand_mark(buf, r, y0, kind, &app.theme);
            }
        }
        LoginUi::None => {
            let (line, action) = match &app.providers[i].auth {
                None => {
                    centered_lines(
                        buf,
                        r,
                        &[vec![
                            (spin, fg(p.faint)),
                            (
                                tr!(" проверяем вход", " checking sign-in", " kiriş tekşirilmoqda"),
                                fg(p.faint),
                            ),
                        ]],
                    );
                    return;
                }
                Some(AuthState::NeedsSetup { message }) => {
                    (message.clone(), tr!("] настроить", "] set up", "] sozlaş"))
                }
                _ => (
                    tr!(
                        "войдите, чтобы слушать свою музыку",
                        "sign in to listen to your music",
                        "musiqangizni tinglaş uçun kiring"
                    )
                    .to_string(),
                    tr!("] войти", "] sign in", "] kiriş"),
                ),
            };
            let lines = vec![
                head.clone(),
                vec![],
                vec![(line.as_str(), fg(p.muted))],
                vec![],
                vec![("[", fg(p.faint)), ("enter", fg(p.muted)), (action, fg(p.faint))],
            ];
            let y0 = centered_lines(buf, r, &lines);
            if !text_icons {
                brand_mark(buf, r, y0, kind, &app.theme);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn device_code(
    buf: &mut Buffer,
    r: Rect,
    name: &str,
    code: &str,
    url: &str,
    qr_url: &str,
    left: f64,
    spin: &str,
    th: &Theme,
    mark: Option<ProviderKind>,
) {
    let p = th.pal;
    let qr = Qr::new(qr_url);
    let mark = mark.map(|k| glyphs::brand_on(k, Size::Large, p.light));
    let mark_h = mark.map_or(0, |m| m.h() + 1);
    let (qw, qh) = qr.as_ref().map_or((0, 0), Qr::size);
    let instr = [
        tr!("откройте ", "open ", "telefonda "),
        url,
        tr!(" на телефоне и введите код", " on your phone and enter the code", " ni oçing va kodni kiriting"),
    ];
    let instr_w = instr.iter().map(|s| text::width(s)).sum::<usize>() as u16;
    let code_w = bigfont::width(code);
    let block_w = instr_w.max(code_w).max(30);
    let block_h = 12u16 + mark_h;
    let show_qr = qr.is_some() && r.width >= qw + 6 + block_w && r.height >= qh;
    let total_w = if show_qr { qw + 6 + block_w } else { block_w };
    let x0 = r.x + r.width.saturating_sub(total_w) / 2;
    let tx = if show_qr { x0 + qw + 6 } else { x0 };
    if show_qr && let Some(q) = &qr {
        let qy = r.y + r.height.saturating_sub(qh) / 2;
        // dark modules on a light quiet zone in every pack; on a light pack the
        // quiet zone is the page itself and the modules are its ink
        let (dark, light) =
            if p.light { (p.text, p.bg_solid) } else { (Rgb::hex(0x0B0D12), Rgb::hex(0xF4F6FF)) };
        q.draw(buf, Rect::new(x0, qy, qw, qh), dark, light);
    }
    let mut y = r.y + r.height.saturating_sub(block_h) / 2;
    if let Some(m) = mark {
        widgets::sprite(buf, tx, y, m, p.text);
        y += mark_h;
    }
    widgets::section(buf, tx, y, block_w, &trf!("вход в {name}", "sign in to {name}", "kiriş: {name}"), th);
    spans(
        buf,
        tx,
        y + 2,
        tx + block_w,
        &[(instr[0], fg(p.muted)), (instr[1], fg(th.accent)), (instr[2], fg(p.muted))],
    );
    // Exact case: Yandex codes are lowercase and ya.ru/device rejects capitals.
    bigfont::draw_exact(buf, tx, y + 4, code, p.ink.color());
    if code.chars().any(|c| c.is_ascii_lowercase()) {
        spans(
            buf,
            tx,
            y + 8,
            tx + block_w,
            &[(
                tr!(
                    "вводите маленькими буквами, как на экране",
                    "type it in lowercase, as on the screen",
                    "kiçik harflar bilan, ekrandagidek kiriting"
                ),
                fg(p.muted),
            )],
        );
    }
    let countdown = if left > 0.0 {
        trf!(
            " ждём подтверждения · код действует {}",
            " waiting for confirmation · {} left",
            " tasdiq kutilmoqda · kod amal qiladi: {}",
            format_duration(Duration::from_secs_f64(left))
        )
    } else {
        tr!(" код устарел", " the code expired", " kod eskirdi").to_string()
    };
    spans(buf, tx, y + 9, tx + block_w, &[(spin, fg(p.faint)), (&countdown, fg(p.faint))]);
    widgets::keycap(buf, tx, y + 11, tx + block_w, "esc", tr!("отмена", "cancel", "bekor qiliş"), th);
}

#[allow(clippy::too_many_arguments)]
fn setup_form(
    app: &App,
    buf: &mut Buffer,
    r: Rect,
    name: &str,
    fields: &[navo_core::SetupField],
    values: &[String],
    focus: usize,
    message: &str,
) {
    let p = app.theme.pal;
    let w = 64u16.min(r.width);
    let x = r.x + (r.width - w) / 2;
    let need = 4 + fields.len() as u16 * 4 + 2;
    let mut y = r.y + r.height.saturating_sub(need) / 2;
    widgets::section(buf, x, y, w, &trf!("настройка: {name}", "setup: {name}", "sozlaş: {name}"), &app.theme);
    y += 1;
    if !message.is_empty() {
        put(buf, x, y, message, w, fg(p.muted));
    }
    y += 2;
    for (fi, f) in fields.iter().enumerate() {
        let focused = fi == focus;
        let label = if f.optional {
            trf!("{} · необязательно", "{} · optional", "{} · ixtiyoriy", f.label)
        } else {
            f.label.clone()
        };
        put(buf, x, y, &label, w, fg(if focused { p.text } else { p.muted }));
        let v = values.get(fi).cloned().unwrap_or_default();
        let shown = if v.is_empty() {
            f.current.clone().unwrap_or_default()
        } else if f.secret {
            "•".repeat(v.chars().count())
        } else {
            v.clone()
        };
        let st = if v.is_empty() { fg(p.faint) } else { fg(p.text) };
        let ex = put(buf, x, y + 1, &shown, w.saturating_sub(1), st);
        if focused && let Some(c) = buf.cell_mut((if v.is_empty() { x } else { ex }, y + 1)) {
            c.set_char('▏').set_fg(app.theme.accent.color());
        }
        widgets::hline(buf, x, y + 2, w, if focused { app.theme.accent_dim(0.6) } else { p.line });
        put(buf, x, y + 3, &f.help, w, fg(p.faint));
        y += 5;
    }
    let mut cx = x;
    for (k, l) in [
        ("enter", tr!("сохранить", "save", "saqlaş")),
        ("tab", tr!("следующее поле", "next field", "keyingi maydon")),
        ("esc", tr!("отмена", "cancel", "bekor qiliş")),
    ] {
        cx = widgets::keycap(buf, cx, y, x + w, k, l, &app.theme) + 3;
    }
}
