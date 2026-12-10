//! Login screens: logged-out card, device code (big code + QR), browser
//! redirect, and the setup form.

use super::bigfont;
use super::qr::Qr;
use super::widgets::{self, bold, fg, put, put_center, spans};
use crate::app::{App, LoginUi};
use crate::text;
use crate::theme::{self, Rgb};
use navo_core::{AuthState, LoginFlow, format_duration};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use std::time::Duration;

fn centered_lines(buf: &mut Buffer, r: Rect, lines: &[Vec<(&str, Style)>]) {
    let h = lines.len() as u16;
    let y0 = r.y + r.height.saturating_sub(h) / 2;
    for (i, parts) in lines.iter().enumerate() {
        let w = widgets::spans_width(parts);
        let x = r.x + r.width.saturating_sub(w) / 2;
        spans(buf, x, y0 + i as u16, r.right(), parts);
    }
}

pub fn draw(app: &mut App, buf: &mut Buffer, r: Rect) {
    let i = app.active;
    let kind = app.providers[i].kind;
    let brand = kind.brand_rgb();
    let brand = Rgb(brand[0], brand[1], brand[2]);
    let dot = app.icons.dot;
    let name = kind.name();
    let spin = widgets::spinner(app.t);
    let r = Rect::new(r.x + 2, r.y + 1, r.width.saturating_sub(4), r.height.saturating_sub(2));

    match &app.providers[i].login {
        LoginUi::Flow {
            flow: LoginFlow::DeviceCode { user_code, verification_url, qr_url, expires_in, .. },
            started,
            ..
        } => {
            let left = (expires_in.as_secs_f64() - (app.t - started)).max(0.0);
            device_code(buf, r, name, user_code, verification_url, qr_url, left, spin, app.theme.accent);
        }
        LoginUi::Flow { flow: LoginFlow::Browser { url, hint }, .. } => {
            let url_s = text::truncate(url, r.width.saturating_sub(4) as usize);
            let hint_s =
                hint.clone().unwrap_or_else(|| "Войдите и разрешите доступ — navo продолжит сам".into());
            let lines = vec![
                vec![(dot, fg(brand)), (" ", fg(theme::FG)), (name, bold(theme::FG))],
                vec![],
                vec![("Откройте ссылку в браузере", fg(theme::MUTED))],
                vec![],
                vec![(url_s.as_str(), fg(app.theme.accent))],
                vec![],
                vec![(hint_s.as_str(), fg(theme::FAINT))],
                vec![],
                vec![(spin, fg(theme::FAINT)), (" Ждём подтверждения", fg(theme::FAINT))],
                vec![],
                vec![("Esc", fg(theme::MUTED)), (" — отмена", fg(theme::FAINT))],
            ];
            centered_lines(buf, r, &lines);
        }
        LoginUi::Starting => {
            centered_lines(buf, r, &[vec![(spin, fg(theme::FAINT)), (" Готовим вход", fg(theme::FAINT))]]);
        }
        LoginUi::Setup { fields, values, focus, message } => {
            let (fields, values, focus, message) = (fields.clone(), values.clone(), *focus, message.clone());
            setup_form(app, buf, r, name, &fields, &values, focus, &message);
        }
        LoginUi::Failed(e) => {
            let e = e.clone();
            let lines = vec![
                vec![(dot, fg(brand)), (" ", fg(theme::FG)), (name, bold(theme::FG))],
                vec![],
                vec![("Не получилось войти: ", fg(theme::MUTED)), (e.as_str(), fg(theme::FG))],
                vec![],
                vec![("Enter", fg(theme::MUTED)), (" — попробовать снова", fg(theme::FAINT))],
            ];
            centered_lines(buf, r, &lines);
        }
        LoginUi::None => {
            let (line, action) = match &app.providers[i].auth {
                None => {
                    centered_lines(
                        buf,
                        r,
                        &[vec![(spin, fg(theme::FAINT)), (" Проверяем вход", fg(theme::FAINT))]],
                    );
                    return;
                }
                Some(AuthState::NeedsSetup { message }) => (message.clone(), " — настроить"),
                _ => ("Войдите, чтобы слушать свою музыку".to_string(), " — войти"),
            };
            let lines = vec![
                vec![(dot, fg(brand)), (" ", fg(theme::FG)), (name, bold(theme::FG))],
                vec![],
                vec![(line.as_str(), fg(theme::MUTED))],
                vec![],
                vec![("Enter", fg(theme::MUTED)), (action, fg(theme::FAINT))],
            ];
            centered_lines(buf, r, &lines);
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
    accent: Rgb,
) {
    let qr = Qr::new(qr_url);
    let (qw, qh) = qr.as_ref().map_or((0, 0), Qr::size);
    let instr = ["Откройте ", url, " на телефоне и введите код"];
    let instr_w = instr.iter().map(|s| text::width(s)).sum::<usize>() as u16;
    let code_w = bigfont::width(code);
    let block_w = instr_w.max(code_w).max(30);
    let block_h = 12u16;
    let show_qr = qr.is_some() && r.width >= qw + 6 + block_w && r.height >= qh;
    let total_w = if show_qr { qw + 6 + block_w } else { block_w };
    let x0 = r.x + r.width.saturating_sub(total_w) / 2;
    let tx = if show_qr { x0 + qw + 6 } else { x0 };
    if show_qr && let Some(q) = &qr {
        let qy = r.y + r.height.saturating_sub(qh) / 2;
        q.draw(buf, Rect::new(x0, qy, qw, qh), Rgb::hex(0x0B0D12), theme::FG);
    }
    let y = r.y + r.height.saturating_sub(block_h) / 2;
    put(buf, tx, y, &format!("Вход в {name}"), block_w, bold(theme::FG));
    spans(
        buf,
        tx,
        y + 2,
        tx + block_w,
        &[(instr[0], fg(theme::MUTED)), (instr[1], fg(accent)), (instr[2], fg(theme::MUTED))],
    );
    bigfont::draw(buf, tx, y + 4, code, theme::FG.color());
    let countdown = if left > 0.0 {
        format!(" Ждём подтверждения · код действует {}", format_duration(Duration::from_secs_f64(left)))
    } else {
        " Код устарел".to_string()
    };
    spans(buf, tx, y + 9, tx + block_w, &[(spin, fg(theme::FAINT)), (&countdown, fg(theme::FAINT))]);
    spans(buf, tx, y + 11, tx + block_w, &[("Esc", fg(theme::MUTED)), (" — отмена", fg(theme::FAINT))]);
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
    let w = 64u16.min(r.width);
    let x = r.x + (r.width - w) / 2;
    let need = 4 + fields.len() as u16 * 4 + 2;
    let mut y = r.y + r.height.saturating_sub(need) / 2;
    put(buf, x, y, &format!("Настройка: {name}"), w, bold(theme::FG));
    y += 1;
    if !message.is_empty() {
        put(buf, x, y, message, w, fg(theme::MUTED));
    }
    y += 2;
    for (fi, f) in fields.iter().enumerate() {
        let focused = fi == focus;
        let label =
            if f.optional { format!("{} · необязательно", f.label) } else { f.label.clone() };
        put(buf, x, y, &label, w, fg(if focused { theme::FG } else { theme::MUTED }));
        let v = values.get(fi).cloned().unwrap_or_default();
        let shown = if v.is_empty() {
            f.current.clone().unwrap_or_default()
        } else if f.secret {
            "•".repeat(v.chars().count())
        } else {
            v.clone()
        };
        let st = if v.is_empty() { fg(theme::FAINT) } else { fg(theme::FG) };
        let ex = put(buf, x, y + 1, &shown, w.saturating_sub(1), st);
        if focused && let Some(c) = buf.cell_mut((if v.is_empty() { x } else { ex }, y + 1)) {
            c.set_char('▏').set_fg(app.theme.accent.color());
        }
        for i in 0..w {
            if let Some(c) = buf.cell_mut((x + i, y + 2)) {
                c.set_char('─').set_fg(if focused {
                    app.theme.accent_dim(0.6).color()
                } else {
                    theme::LINE.color()
                });
            }
        }
        put(buf, x, y + 3, &f.help, w, fg(theme::FAINT));
        y += 5;
    }
    let hints = [
        ("Enter", fg(theme::MUTED)),
        (" — сохранить   ", fg(theme::FAINT)),
        ("Tab", fg(theme::MUTED)),
        (" — следующее поле   ", fg(theme::FAINT)),
        ("Esc", fg(theme::MUTED)),
        (" — отмена", fg(theme::FAINT)),
    ];
    spans(buf, x, y, x + w, &hints);
    let _ = put_center;
}
