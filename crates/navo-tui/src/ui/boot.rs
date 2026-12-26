//! Boot sequence (≤ 900 ms): the wordmark reveals under a scanline sweep with
//! a short RGB-split glitch, then a few log lines type out with real data
//! (version, audio device, accounts, cover mode). Any key skips it.

use super::widgets::{self, fg, put};
use crate::app::{App, ArtKind};
use crate::glyphs::{self, Size};
use crate::text;
use navo_core::AuthState;
use navo_core::tr;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

/// One `> key   value … status` line.
struct Line {
    key: &'static str,
    value: String,
    ok: Option<bool>,
}

fn lines(app: &App) -> Vec<Line> {
    let mut v = Vec::with_capacity(5);
    v.push(Line {
        key: "navo",
        value: format!("v{} · {}", navo_core::VERSION, std::env::consts::OS),
        ok: None,
    });
    v.push(Line {
        key: "audio",
        value: app
            .audio_device
            .clone()
            .unwrap_or_else(|| tr!("устройство не найдено", "no device found", "qurilma topilmadi").into()),
        ok: Some(app.audio_device.is_some()),
    });
    for p in &app.providers {
        let (value, ok) = match &p.auth {
            None => (tr!("проверяем вход", "checking sign-in", "kiriş tekşirilmoqda").to_string(), None),
            Some(AuthState::LoggedIn(u)) => {
                let plan = u.subscription.as_deref().filter(|s| !s.is_empty()).map(|s| format!(" · {s}"));
                (format!("{}{}", u.display_name, plan.unwrap_or_default()), Some(true))
            }
            Some(AuthState::LoggedOut) => {
                (tr!("вход не выполнен", "not signed in", "kiriş qilinmagan").to_string(), Some(false))
            }
            Some(AuthState::NeedsSetup { .. }) => {
                (tr!("нужна настройка", "setup needed", "sozlaş kerak").to_string(), Some(false))
            }
        };
        v.push(Line { key: p.kind.id(), value, ok });
    }
    let (value, ok) = match app.art {
        ArtKind::Sixel => (app.image_label(), Some(true)),
        ArtKind::Blocks => (tr!("блоки", "blocks", "bloklar").to_string(), Some(true)),
        ArtKind::Off => (tr!("выключены", "off", "öçiq").to_string(), None),
    };
    v.push(Line { key: "art", value, ok });
    v
}

/// Draw the boot frame; `p` is the sequence progress 0..1.
pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect, p: f64) {
    let pal = app.theme.pal;
    let word = glyphs::wordmark();
    let ww = word.w();
    let wh = word.h();
    let logs = lines(app);
    let block_h = wh + 2 + logs.len() as u16;
    let x0 = area.x + area.width.saturating_sub(ww.max(44)) / 2;
    let y0 = area.y + area.height.saturating_sub(block_h) / 2;

    // 1. wordmark reveal with a scanline sweep: columns appear left → right
    //    in the first 35 %, then an RGB split for a moment
    let reveal = (p / 0.35).clamp(0.0, 1.0) as f32;
    let shown_cols = (reveal * (ww as f32 + 2.0)) as u16;
    let glitch = (0.38..0.5).contains(&p);
    let wx = x0;
    if glitch {
        // cyan ghost left, magenta ghost right, slice offset in the middle rows
        let ghost = widgets::sprite;
        ghost(buf, wx.saturating_sub(1), y0, word, app.theme.dim(pal.primary, 0.75));
        ghost(buf, wx + 1, y0, word, app.theme.dim(pal.secondary, 0.75));
    }
    // draw the mark then hide columns not yet revealed
    widgets::sprite(buf, wx, y0, word, pal.ink);
    if glitch && wh >= 2 {
        // tear: shift the middle row by one cell
        let row = y0 + wh / 2;
        for x in (wx..wx + ww).rev() {
            let sym = buf.cell((x, row)).map(|c| c.symbol().to_string()).unwrap_or_default();
            let fgc = buf.cell((x, row)).map(|c| c.fg);
            if let (Some(c), Some(f)) = (buf.cell_mut((x + 1, row)), fgc) {
                c.set_symbol(&sym).set_fg(f);
            }
        }
        if let Some(c) = buf.cell_mut((wx, row)) {
            c.set_char(' ');
        }
    }
    if shown_cols < ww + 2 {
        for x in wx + shown_cols..wx + ww + 2 {
            for y in y0..y0 + wh {
                if let Some(c) = buf.cell_mut((x, y)) {
                    c.set_char(' ');
                }
            }
        }
        // the scanline itself
        if shown_cols > 0 && shown_cols <= ww + 1 {
            for y in y0..y0 + wh {
                if let Some(c) = buf.cell_mut((wx + shown_cols - 1, y)) {
                    c.set_char('▌').set_fg(pal.text.color());
                }
            }
        }
    }

    // 2. log lines type out between 40 % and 95 %
    let ly = y0 + wh + 1;
    let total_chars: usize = logs.iter().map(|l| 10 + text::width(&l.value) + 6).sum();
    let typed_all = (((p - 0.4) / 0.55).clamp(0.0, 1.0) * total_chars as f64) as usize;
    let mut budget = typed_all;
    let keyw = 8u16;
    for (i, l) in logs.iter().enumerate() {
        if budget == 0 {
            break;
        }
        let y = ly + i as u16;
        let x = put(buf, x0, y, ">", 1, fg(pal.faint)) + 1;
        put(buf, x, y, l.key, keyw, fg(pal.muted));
        let x = x0 + 2 + keyw;
        let vw = text::width(&l.value);
        let line_len = 10 + vw + 6;
        if budget >= line_len {
            budget -= line_len;
            let xe = put(buf, x, y, &l.value, area.right().saturating_sub(x + 8), fg(pal.text));
            if let Some(ok) = l.ok {
                let (s, c) = if ok { ("ok", pal.ok) } else { ("--", pal.warn) };
                put(buf, xe + 1, y, "…", 1, fg(pal.faint));
                put(buf, xe + 3, y, s, 2, fg(c));
            }
        } else {
            // partially typed value with a block cursor
            let n = budget.saturating_sub(10).min(vw);
            let part = text::truncate(&l.value, n + 1);
            let part = part.trim_end_matches('…');
            let xe = put(buf, x, y, part, area.right().saturating_sub(x + 8), fg(pal.text));
            widgets::cell(buf, xe, y, '▌', pal.primary);
            budget = 0;
        }
    }
    // hint
    if p > 0.6 {
        let hint = tr!("любая клавиша — пропустить", "any key — skip", "istalgan tugma — ötkazib yuboriş");
        let hw = text::width(hint) as u16;
        put(
            buf,
            area.x + area.width.saturating_sub(hw) / 2,
            area.bottom().saturating_sub(2),
            hint,
            hw,
            fg(pal.line.mix(pal.faint, 0.8)),
        );
    }
    // brand marks of the services in the corner, large
    if area.width >= 100 && area.height >= 24 {
        let mut bx = area.right().saturating_sub(4);
        for pr in app.providers.iter().rev() {
            let sp = glyphs::brand_on(pr.kind, Size::Large, pal.light);
            bx = bx.saturating_sub(sp.w() + 2);
            widgets::sprite(buf, bx, area.bottom().saturating_sub(sp.h() + 2), sp, pal.text);
        }
    }
}
