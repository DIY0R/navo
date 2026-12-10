//! Full-screen "сейчас играет": big cover, big title, synced lyrics or what's
//! next, a large visualizer, sprite transport controls. Neon theme adds a very
//! dim "data rain" behind everything.

use super::bigfont;
use super::widgets::{self, bold, cell, fg, put, put_center, put_right, spans};
use crate::app::{App, ArtKind, Hit, Load};
use crate::glyphs::Glyph;
use crate::text;
use navo_core::{PlayState, RepeatMode, format_duration};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

/// Very dim falling characters in every third column (neon + motion only).
fn rain(app: &App, buf: &mut Buffer, area: Rect) {
    if !app.theme.fx() || !app.is_playing() {
        return;
    }
    let p = app.theme.pal;
    const CHARS: &[char] = &['0', '1', '7', '·', 'x', '+', ':', '/', '|', '-'];
    let t = app.t;
    let h = area.height as i32;
    for col in (2..area.width).step_by(4) {
        let seed = (col as u32).wrapping_mul(2654435761) >> 8;
        let speed = 4.0 + (seed % 5) as f64; // cells per second
        let trail = 5 + (seed % 5) as i32;
        let period = h + trail + (seed % 7) as i32;
        let head = ((t * speed + (seed % 97) as f64) as i32) % period;
        for k in 0..trail {
            let y = head - k;
            if y < 2 || y >= h {
                continue;
            }
            let fade = 1.0 - k as f32 / trail as f32;
            let c = p.line.mix(p.primary, 0.08 + 0.24 * fade * fade);
            let ch = CHARS[((seed as i32 + y * 31 + (t * 2.0) as i32) as usize) % CHARS.len()];
            cell(buf, area.x + col, area.y + y as u16, ch, c);
        }
    }
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let p = app.theme.pal;
    // rain only behind the content block, never over the visualizer/progress/controls
    let bottom_zone = 6 + if area.height >= 32 {
        6
    } else if area.height >= 24 {
        4
    } else {
        0
    };
    rain(app, buf, Rect::new(area.x, area.y, area.width, area.height.saturating_sub(bottom_zone)));
    let x0 = area.x + 4;
    let right = area.right().saturating_sub(4);
    let w = right.saturating_sub(x0);
    let top = area.y + 1;
    widgets::section(buf, x0, top, 30, "сейчас играет", &app.theme);
    let cx = put_right(buf, right, top, "[esc]", fg(p.faint));
    if let Some(c) = buf.cell_mut((cx + 1, top)) {
        c.set_fg(p.muted.color());
    }
    app.hits.push((Rect::new(cx, top, 5, 1), Hit::Close));
    if let Some(o) = super::origin_label(app) {
        put_right(buf, cx.saturating_sub(3), top, &o, fg(p.faint));
    }

    // bottom zone, from the bottom up: key hints, controls (2 rows), progress, visualizer
    let h = area.bottom();
    let ctl_y = h - 4;
    let prog_y = h - 6;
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
    let has_right = w >= 100;
    let text_rows = if has_right { 0 } else { 4 };
    let mut ch = content_h.saturating_sub(text_rows);
    let max_cw = if has_right { w * 42 / 100 } else { w };
    ch = ch.min(max_cw / 2);
    let cw = ch * 2;
    let cover_x = if has_right { x0 } else { x0 + w.saturating_sub(cw) / 2 };
    let track = app.now.clone();
    if app.art != ArtKind::Off && ch >= 4 {
        let url = track.as_ref().and_then(|t| t.cover_url.clone());
        // clear the rain behind the cover so half blocks sit on a clean background
        widgets::fill(buf, Rect::new(cover_x, content_top, cw, ch), app.theme.bg());
        super::cover(app, buf, Rect::new(cover_x, content_top, cw, ch), url.as_deref(), 3.0);
    } else {
        ch = 0;
    }

    let hot = if p.is_neon() { p.primary } else { p.text };
    match &track {
        Some(t) => {
            let title = t.full_title();
            let artist = t.artist_line();
            let album = t.album.as_ref().map(|a| a.title.clone()).unwrap_or_default();
            if has_right {
                let px = cover_x + cw + 6;
                let pw = right.saturating_sub(px);
                let panel_bg = Rect::new(px, content_top, pw, content_h + 1);
                widgets::fill(buf, panel_bg, app.theme.bg());
                // big title: half blocks if it fits, sextants if those fit, else bold text
                let pr = app.decrypt_progress();
                let shown =
                    if pr < 1.0 { text::decrypt(&title, pr, (app.t * 30.0) as u32) } else { title.clone() };
                let mut y = content_top;
                if bigfont::supported(&title) && bigfont::width(&title) <= pw && content_h >= 12 {
                    let s = if pr < 1.0 && bigfont::supported(&shown) { &shown } else { &title };
                    bigfont::draw(buf, px, y, s, hot.color());
                    y += bigfont::ROWS + 1;
                } else if bigfont::supported(&title) && bigfont::width_small(&title) <= pw && content_h >= 10
                {
                    let s = if pr < 1.0 && bigfont::supported(&shown) { &shown } else { &title };
                    bigfont::draw_small(buf, px, y, s, hot.color());
                    y += bigfont::ROWS_SMALL + 1;
                } else {
                    put(buf, px, y, &shown, pw, bold(hot));
                    y += 1;
                }
                let mut parts = vec![(artist.as_str(), fg(p.text))];
                if !album.is_empty() {
                    parts.push(("  ·  ", fg(p.faint)));
                    parts.push((album.as_str(), fg(p.muted)));
                }
                let ex = spans(buf, px, y, right, &parts);
                if t.liked == Some(true) {
                    put(
                        buf,
                        ex + 2,
                        y,
                        if app.text_icons() { app.icons.heart } else { "♥" },
                        1,
                        fg(p.secondary),
                    );
                }
                y += 2;
                // right panel: lyrics, or what's next
                let panel = Rect::new(px, y, pw, content_bottom.saturating_sub(y));
                let has_lyrics = matches!(app.current_lyrics(), Some(Load::Ready(Some(l))) if !l.lines.is_empty())
                    || matches!(app.current_lyrics(), Some(Load::Loading));
                if has_lyrics {
                    super::views::lyrics_body(app, buf, panel, false);
                } else {
                    up_next(app, buf, panel);
                }
            } else {
                let ty = content_top + ch + u16::from(ch > 0);
                let ta = Rect::new(x0, ty, w, 1);
                widgets::fill(buf, Rect::new(x0, ty, w, 3), app.theme.bg());
                let pr = app.decrypt_progress();
                let shown =
                    if pr < 1.0 { text::decrypt(&title, pr, (app.t * 30.0) as u32) } else { title.clone() };
                put_center(buf, ta, ty, &text::truncate(&shown, w as usize), bold(hot));
                put_center(buf, ta, ty + 1, &text::truncate(&artist, w as usize), fg(p.muted));
                if !album.is_empty() {
                    put_center(buf, ta, ty + 2, &text::truncate(&album, w as usize), fg(p.faint));
                }
            }
        }
        None => {
            let ty = content_top + ch + u16::from(ch > 0);
            put(
                buf,
                if has_right { cover_x + cw + 6 } else { x0 },
                ty.min(content_bottom),
                "ничего не играет",
                30,
                fg(p.muted),
            );
        }
    }

    // visualizer
    if viz_h > 0 {
        let bands = app.spectrum.clone();
        let peaks = app.peaks.clone();
        let style = app.viz;
        widgets::fill(buf, Rect::new(x0, viz_top, w, viz_h), app.theme.bg());
        widgets::visualizer(buf, Rect::new(x0, viz_top, w, viz_h), &bands, &peaks, style, &app.theme, true);
    }

    // progress
    widgets::fill(buf, Rect::new(area.x, prog_y, area.width, h - prog_y), app.theme.bg());
    let dur = app.duration();
    let el = if track.is_some() { format_duration(app.pos) } else { "—".into() };
    let tot = if track.is_some() && !dur.is_zero() { format_duration(dur) } else { "—".into() };
    put(buf, x0, prog_y, &el, 8, fg(p.muted));
    let bx = x0 + 8;
    let bw = w.saturating_sub(16);
    let frac = if dur.is_zero() { 0.0 } else { app.pos.as_secs_f64() / dur.as_secs_f64() };
    let level = if app.is_playing() { app.level } else { 0.0 };
    widgets::progress(buf, bx, prog_y, bw, frac, app.snap.buffered, level, &app.theme);
    app.hits.push((Rect::new(bx, prog_y, bw, 1), Hit::Progress));
    put_right(buf, right, prog_y, &tot, fg(p.faint));

    // controls, centred
    let playing = app.snap.state == PlayState::Playing;
    let shuf = app.queue.shuffle();
    let rep = app.queue.repeat();
    let main_ink = if p.is_neon() { p.primary } else { p.text };
    let controls_x;
    let mut controls_end = x0;
    if app.text_icons() {
        let ic = app.icons;
        let rep_s = if rep == RepeatMode::One { ic.repeat_one } else { ic.repeat };
        let items: [(&str, ratatui::style::Style, Hit); 5] = [
            (ic.shuffle, fg(if shuf { p.text } else { p.faint }), Hit::Shuffle),
            (ic.prev, fg(p.muted), Hit::Prev),
            (if playing { ic.pause } else { ic.play }, bold(p.text), Hit::Toggle),
            (ic.next, fg(p.muted), Hit::Next),
            (rep_s, fg(if rep == RepeatMode::Off { p.faint } else { p.text }), Hit::Repeat),
        ];
        let gap = 5u16;
        let total: u16 = items.iter().map(|(s, _, _)| text::width(s) as u16).sum::<u16>() + gap * 4;
        let mut x = x0 + w.saturating_sub(total) / 2;
        controls_x = x;
        for (s, st, hit) in items {
            let sw = text::width(s) as u16;
            put(buf, x, ctl_y, s, sw, st);
            app.hits.push((Rect::new(x, ctl_y, sw.max(1), 1), hit));
            x += sw + gap;
            controls_end = x;
        }
    } else {
        let items: [(Glyph, crate::theme::Rgb, &str, Hit); 5] = [
            (Glyph::Shuffle, if shuf { p.ok } else { p.faint }, "s", Hit::Shuffle),
            (Glyph::Prev, p.muted, "p", Hit::Prev),
            (if playing { Glyph::Pause } else { Glyph::Play }, main_ink, "space", Hit::Toggle),
            (Glyph::Next, p.muted, "n", Hit::Next),
            (
                if rep == RepeatMode::One { Glyph::RepeatOne } else { Glyph::Repeat },
                if rep == RepeatMode::Off { p.faint } else { p.ok },
                "r",
                Hit::Repeat,
            ),
        ];
        let gap = 4u16;
        let total: u16 =
            items.iter().map(|(g, ..)| crate::glyphs::glyph(*g, crate::glyphs::Size::Large).w()).sum::<u16>()
                + gap * 4;
        let mut x = x0 + w.saturating_sub(total) / 2;
        controls_x = x;
        for (g, ink, key, hit) in items {
            let sp = crate::glyphs::glyph(g, crate::glyphs::Size::Large);
            widgets::sprite(buf, x, ctl_y, sp, ink);
            let kw = text::width(key) as u16;
            put(buf, x + sp.w().saturating_sub(kw) / 2, ctl_y + sp.h(), key, kw, fg(p.faint));
            app.hits.push((Rect::new(x, ctl_y, sp.w(), sp.h()), hit));
            x += sp.w() + gap;
            controls_end = x;
        }
    }
    let vol = (app.snap.volume.clamp(0.0, 1.0) * 100.0).round() as u32;
    let vx = put_right(buf, right, ctl_y, &format!("{vol:>3} %"), fg(p.faint));
    if vx.saturating_sub(12) > controls_end + 1 {
        widgets::volume(buf, vx.saturating_sub(12), ctl_y, 10, app.snap.volume, &app.theme);
        app.hits.push((Rect::new(vx.saturating_sub(12), ctl_y, 10, 1), Hit::Volume));
    }
    if let Some(i) = &app.snap.info {
        let tech = match i.sample_rate {
            Some(r) => format!("{} · {}", i.codec, text::khz(r)),
            None => i.codec.clone(),
        };
        if x0 + text::width(&tech) as u16 + 3 < controls_x {
            put(buf, x0, ctl_y, &tech, 30, fg(p.faint));
        }
    }
}

fn up_next(app: &App, buf: &mut Buffer, r: Rect) {
    let p = app.theme.pal;
    let up: Vec<_> =
        app.queue.upcoming().into_iter().take(r.height.saturating_sub(2) as usize).cloned().collect();
    widgets::section(buf, r.x, r.y, r.width, "дальше", &app.theme);
    if up.is_empty() {
        put(buf, r.x, r.y + 2, "очередь закончится на этом треке", r.width, fg(p.faint));
        return;
    }
    for (i, t) in up.iter().enumerate() {
        let y = r.y + 2 + i as u16;
        let idx = text::index(i, up.len());
        let x = put(buf, r.x, y, &idx, 4, fg(p.line.mix(p.faint, 0.8)));
        let x = spans(
            buf,
            x + 1,
            y,
            r.right().saturating_sub(7),
            &[
                (&t.title, fg(if i == 0 { p.text } else { p.muted })),
                ("  ", fg(p.faint)),
                (&t.artist_line(), fg(p.faint)),
            ],
        );
        let _ = x;
        put_right(buf, r.right(), y, &format_duration(t.duration()), fg(p.faint));
    }
}
