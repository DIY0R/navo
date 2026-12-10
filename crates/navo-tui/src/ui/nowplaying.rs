//! Full-screen "Сейчас играет": big cover, lyrics or what's next, a large visualizer.

use super::widgets::{self, bold, fg, put, put_center, put_right, spans};
use crate::app::{App, ArtKind, Hit, Load};
use crate::text;
use crate::theme;
use navo_core::{PlayState, RepeatMode, format_duration};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let x0 = area.x + 4;
    let right = area.right().saturating_sub(4);
    let w = right.saturating_sub(x0);
    let top = area.y + 1;
    put(buf, x0, top, "Сейчас играет", 20, fg(theme::FAINT));
    let cx = put_right(buf, right, top, "Esc", fg(theme::FAINT));
    app.hits.push((Rect::new(cx, top, 3, 1), Hit::Close));
    if let Some(o) = super::origin_label(app) {
        put_right(buf, cx.saturating_sub(3), top, &o, fg(theme::FAINT));
    }

    // bottom zone, from the bottom up
    let h = area.bottom();
    let ctl_y = h - 3;
    let prog_y = h - 5;
    let viz_h: u16 = if area.height >= 32 {
        5
    } else if area.height >= 24 {
        3
    } else {
        0
    };
    let viz_top = prog_y.saturating_sub(1 + viz_h);
    let content_top = top + 2;
    let content_bottom = if viz_h > 0 { viz_top.saturating_sub(1) } else { prog_y.saturating_sub(1) };
    let content_h = content_bottom.saturating_sub(content_top);

    // cover + text block
    let text_rows = 4;
    let mut ch = content_h.saturating_sub(text_rows);
    let max_cw = if w >= 100 { w * 42 / 100 } else { w };
    ch = ch.min(max_cw / 2);
    let cw = ch * 2;
    let has_right = w >= 100;
    let cover_x = if has_right { x0 } else { x0 + w.saturating_sub(cw) / 2 };
    let track = app.now.clone();
    if app.art != ArtKind::Off && ch >= 4 {
        let url = track.as_ref().and_then(|t| t.cover_url.clone());
        super::cover(app, buf, Rect::new(cover_x, content_top, cw, ch), url.as_deref(), 3.0);
    } else {
        ch = 0;
    }
    let ty = content_top + ch + u16::from(ch > 0);
    let text_area = Rect::new(cover_x, ty, if has_right { cw.max(30) } else { cw.max(w) }, 3);
    match &track {
        Some(t) => {
            let liked = if t.liked == Some(true) { format!("  {}", app.icons.heart) } else { String::new() };
            let title = format!("{}{liked}", t.full_title());
            let artist = t.artist_line();
            let album = t.album.as_ref().map(|a| a.title.clone()).unwrap_or_default();
            if has_right {
                put(buf, text_area.x, ty, &title, text_area.width, bold(theme::FG));
                put(buf, text_area.x, ty + 1, &artist, text_area.width, fg(theme::MUTED));
                put(buf, text_area.x, ty + 2, &album, text_area.width, fg(theme::FAINT));
            } else {
                let ta = Rect::new(x0, ty, w, 1);
                put_center(buf, ta, ty, &text::truncate(&title, w as usize), bold(theme::FG));
                put_center(buf, ta, ty + 1, &text::truncate(&artist, w as usize), fg(theme::MUTED));
            }
        }
        None => {
            put(buf, text_area.x, ty, "Ничего не играет", text_area.width, fg(theme::MUTED));
        }
    }

    // right panel: lyrics, or what's next
    if has_right {
        let px = cover_x + cw.max(30) + 8;
        let panel = Rect::new(px, content_top, right.saturating_sub(px), content_h + 1);
        let has_lyrics = matches!(app.current_lyrics(), Some(Load::Ready(Some(l))) if !l.lines.is_empty())
            || matches!(app.current_lyrics(), Some(Load::Loading));
        if has_lyrics {
            super::views::lyrics_body(app, buf, panel, false);
        } else {
            up_next(app, buf, panel);
        }
    }

    // visualizer
    if viz_h > 0 {
        let bands = app.spectrum.clone();
        let style = app.viz;
        widgets::visualizer(buf, Rect::new(x0, viz_top, w, viz_h), &bands, style, &app.theme, true);
    }

    // progress
    let dur = app.duration();
    let el = if track.is_some() { format_duration(app.pos) } else { "—".into() };
    let tot = if track.is_some() && !dur.is_zero() { format_duration(dur) } else { "—".into() };
    put(buf, x0, prog_y, &el, 8, fg(theme::MUTED));
    let bx = x0 + 8;
    let bw = w.saturating_sub(16);
    let frac = if dur.is_zero() { 0.0 } else { app.pos.as_secs_f64() / dur.as_secs_f64() };
    widgets::progress(buf, bx, prog_y, bw, frac, &app.theme);
    app.hits.push((Rect::new(bx, prog_y, bw, 1), Hit::Progress));
    put_right(buf, right, prog_y, &tot, fg(theme::FAINT));

    // controls, centred
    let ic = app.icons;
    let playing = app.snap.state == PlayState::Playing;
    let shuf = app.queue.shuffle();
    let rep = app.queue.repeat();
    let rep_s = if rep == RepeatMode::One { ic.repeat_one } else { ic.repeat };
    let items: [(&str, ratatui::style::Style, Hit); 5] = [
        (ic.shuffle, fg(if shuf { theme::FG } else { theme::FAINT }), Hit::Shuffle),
        (ic.prev, fg(theme::MUTED), Hit::Prev),
        (if playing { ic.pause } else { ic.play }, bold(theme::FG), Hit::Toggle),
        (ic.next, fg(theme::MUTED), Hit::Next),
        (rep_s, fg(if rep == RepeatMode::Off { theme::FAINT } else { theme::FG }), Hit::Repeat),
    ];
    let gap = 5u16;
    let total: u16 = items.iter().map(|(s, _, _)| text::width(s) as u16).sum::<u16>() + gap * 4;
    let mut x = x0 + w.saturating_sub(total) / 2;
    let controls_x = x;
    for (s, st, hit) in items {
        let sw = text::width(s) as u16;
        put(buf, x, ctl_y, s, sw, st);
        app.hits.push((Rect::new(x, ctl_y, sw.max(1), 1), hit));
        x += sw + gap;
    }
    let vol = (app.snap.volume.clamp(0.0, 1.0) * 100.0).round() as u32;
    put_right(buf, right, ctl_y, &format!("{vol} %"), fg(theme::FAINT));
    if let Some(i) = &app.snap.info {
        let tech = match i.sample_rate {
            Some(r) => format!("{} · {}", i.codec, text::khz(r)),
            None => i.codec.clone(),
        };
        if x0 + text::width(&tech) as u16 + 3 < controls_x {
            put(buf, x0, ctl_y, &tech, 30, fg(theme::FAINT));
        }
    }
}

fn up_next(app: &App, buf: &mut Buffer, r: Rect) {
    let up: Vec<_> =
        app.queue.upcoming().into_iter().take(r.height.saturating_sub(2) as usize).cloned().collect();
    put(buf, r.x, r.y, "Дальше", r.width, bold(theme::MUTED));
    if up.is_empty() {
        put(buf, r.x, r.y + 2, "Очередь закончится на этом треке", r.width, fg(theme::FAINT));
        return;
    }
    for (i, t) in up.iter().enumerate() {
        let y = r.y + 2 + i as u16;
        let x = spans(
            buf,
            r.x,
            y,
            r.right().saturating_sub(7),
            &[
                (&t.title, fg(if i == 0 { theme::FG } else { theme::MUTED })),
                ("  ", fg(theme::FAINT)),
                (&t.artist_line(), fg(theme::FAINT)),
            ],
        );
        let _ = x;
        put_right(buf, r.right(), y, &format_duration(t.duration()), fg(theme::FAINT));
    }
}
