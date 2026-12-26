//! Full-screen "сейчас играет": big cover, big title, synced lyrics or what's
//! next, a large visualizer, sprite transport controls. Neon theme adds a very
//! dim "data rain" behind everything.

use super::bigfont;
use super::widgets::{self, bold, cell, fg, put, put_center, put_right, spans};
use crate::app::{App, ArtKind, Hit, Load};
use crate::glyphs::Glyph;
use crate::text;
use navo_core::tr;
use navo_core::{PlayState, RepeatMode, format_duration};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

/// Minimum number of blank cells between a rain glyph and any content zone.
/// A rain cell's Chebyshev distance to every zone is at least
/// `RAIN_CLEARANCE + 1`, so two clear cells always separate the two.
pub(crate) const RAIN_CLEARANCE: u16 = 2;

/// A rectangle the now-playing screen draws content into, with a name for
/// test messages. The rain is masked with these every frame.
pub(crate) type Zone = (&'static str, Rect);

/// Chebyshev distance from cell `(x, y)` to `r` (0 inside, 1 adjacent).
pub(crate) fn distance(r: Rect, x: u16, y: u16) -> u16 {
    let axis = |v: u16, lo: u16, hi: u16| {
        if v < lo {
            lo - v
        } else if v >= hi {
            v - hi + 1
        } else {
            0
        }
    };
    axis(x, r.x, r.right()).max(axis(y, r.y, r.bottom()))
}

/// Whether `(x, y)` is too close to a content zone for a rain glyph.
pub(crate) fn masked(zones: &[Zone], x: u16, y: u16) -> bool {
    zones.iter().any(|&(_, r)| r.width > 0 && r.height > 0 && distance(r, x, y) <= RAIN_CLEARANCE)
}

/// Side margin of the full-screen layout. Wider when the neon effects are on
/// so the data rain has room in the margins: the content block starts at
/// `area.x + margin`, the rain stays in columns `1 ..= margin - 3`. On top of
/// that every rain cell is masked against the content zones of the frame.
pub(crate) fn margin(area: Rect, fx: bool) -> u16 {
    if fx && area.width >= 100 { 8 } else { 4 }
}

/// The two rain rectangles (left and right margin), empty when there is no room.
pub(crate) fn rain_rects(area: Rect, margin: u16) -> [Rect; 2] {
    let w = margin.saturating_sub(3);
    let h = area.height.saturating_sub(3); // keep off the status line
    if margin < 8 || w == 0 || h == 0 {
        return [Rect::default(); 2];
    }
    [
        Rect::new(area.x + 1, area.y + 1, w, h),
        Rect::new(area.right().saturating_sub(margin).saturating_add(2), area.y + 1, w, h),
    ]
}

const RAIN_CHARS: &[char] = &['0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '0', '1', ':', '|'];

fn hash32(mut v: u32) -> u32 {
    v ^= v >> 16;
    v = v.wrapping_mul(0x7feb_352d);
    v ^= v >> 15;
    v = v.wrapping_mul(0x846c_a68b);
    v ^ (v >> 16)
}

/// Data rain: one stream per odd margin column, falling at its own speed with a
/// bright head and a 4–8 cell tail fading quadratically into the hairline
/// colour, then a long gap before the next drop so only a few streams are
/// visible at a time. The glyphs of a drop are fixed for its whole fall (they
/// are hashed by column, row and drop number), so a still frame reads as
/// vertical streaks, not as flickering noise. Neon + motion + playing only.
///
/// Drawn after the content: a cell is only written when it is blank and more
/// than [`RAIN_CLEARANCE`] cells away from every zone in `mask`.
pub(crate) fn rain(app: &App, buf: &mut Buffer, area: Rect, mask: &[Zone]) {
    if !app.theme.fx() || !app.is_playing() || area.width == 0 || area.height == 0 {
        return;
    }
    let p = app.theme.pal;
    let t = app.t;
    let h = area.height as i32;
    // every other column, so two neighbouring drops never read as one wide one
    for col in (0..area.width).step_by(2) {
        let seed = hash32((area.x + col) as u32 ^ 0x9e37_79b9);
        let speed = 2.5 + (seed % 100) as f64 / 100.0 * 4.0; // 2.5–6.5 cells/s
        let tail = 4 + ((seed >> 8) % 5) as i32; // 4–8
        let gap = 14 + ((seed >> 16) % 30) as i32; // rows of nothing between drops
        let period = h + tail + gap;
        let pos = t * speed + (seed >> 20) as f64;
        let drop = (pos / period as f64).floor() as u32;
        let head = (pos % period as f64) as i32;
        for k in 0..=tail {
            let y = head - k;
            if y < 0 || y >= h {
                continue;
            }
            let fade = 1.0 - k as f32 / (tail + 1) as f32;
            let c = if k == 0 {
                p.line.mix(p.primary, 0.85)
            } else {
                p.line.mix(p.primary, 0.05 + 0.30 * fade * fade)
            };
            let g = hash32(seed ^ (y as u32).wrapping_mul(0x0101_0101) ^ drop.wrapping_mul(0x5bd1_e995));
            let ch = RAIN_CHARS[g as usize % RAIN_CHARS.len()];
            let (cx, cy) = (area.x + col, area.y + y as u16);
            if masked(mask, cx, cy) || buf.cell((cx, cy)).is_none_or(|c| c.symbol() != " ") {
                continue;
            }
            cell(buf, cx, cy, ch, c);
        }
    }
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let m = margin(area, app.theme.fx());
    let zones = draw_content(app, buf, area, m);
    for r in rain_rects(area, m) {
        rain(app, buf, r, &zones);
    }
}

/// Draw everything but the rain and return the content zones (cover, title,
/// artist line, lyrics / up next, spectrum, progress, controls, header).
pub(crate) fn draw_content(app: &mut App, buf: &mut Buffer, area: Rect, m: u16) -> Vec<Zone> {
    let p = app.theme.pal;
    let mut zones: Vec<Zone> = Vec::with_capacity(10);
    let x0 = area.x + m;
    let right = area.right().saturating_sub(m);
    let w = right.saturating_sub(x0);
    let top = area.y + 1;
    zones.push(("header", Rect::new(x0, top, w, 1)));
    widgets::section(buf, x0, top, 30, tr!("сейчас играет", "now playing", "hozir ijroda"), &app.theme);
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
        zones.push(("cover", Rect::new(cover_x, content_top, cw, ch)));
    } else {
        ch = 0;
    }

    let hot = p.ink;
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
                zones.push((
                    "title",
                    Rect::new(px, content_top, pw, y.saturating_sub(content_top + 1).max(1)),
                ));
                zones.push(("artist", Rect::new(px, y, pw, 1)));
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
                // the lyrics marker `▌` sits two cells left of the panel
                zones.push((
                    "panel",
                    Rect::new(px.saturating_sub(2), y, pw + 2, content_bottom.saturating_sub(y)),
                ));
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
                zones.push(("title", Rect::new(x0, ty, w, 1)));
                zones.push(("artist", Rect::new(x0, ty + 1, w, 2)));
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
            let tx = if has_right { cover_x + cw + 6 } else { x0 };
            put(
                buf,
                tx,
                ty.min(content_bottom),
                tr!("ничего не играет", "nothing playing", "heç narsa ijro etilmayapti"),
                30,
                fg(p.muted),
            );
            zones.push(("title", Rect::new(tx, ty.min(content_bottom), 30, 1)));
        }
    }

    // visualizer
    if viz_h > 0 {
        let bands = app.spectrum.clone();
        let peaks = app.peaks.clone();
        let style = app.viz;
        widgets::fill(buf, Rect::new(x0, viz_top, w, viz_h), app.theme.bg());
        zones.push(("spectrum", Rect::new(x0, viz_top, w, viz_h)));
        widgets::visualizer(buf, Rect::new(x0, viz_top, w, viz_h), &bands, &peaks, style, &app.theme, true);
    }

    // progress
    widgets::fill(buf, Rect::new(x0 - 2, prog_y, w + 4, h - prog_y), app.theme.bg());
    zones.push(("progress", Rect::new(x0 - 2, prog_y, w + 4, 1)));
    // controls: sprites (2 rows) + key hints, tech info on the left, volume on the right
    zones.push(("controls", Rect::new(x0, ctl_y, w, 3)));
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
    let main_ink = p.ink;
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
    zones
}

fn up_next(app: &App, buf: &mut Buffer, r: Rect) {
    let p = app.theme.pal;
    let up: Vec<_> =
        app.queue.upcoming().into_iter().take(r.height.saturating_sub(2) as usize).cloned().collect();
    widgets::section(buf, r.x, r.y, r.width, tr!("дальше", "up next", "keyingi"), &app.theme);
    if up.is_empty() {
        put(
            buf,
            r.x,
            r.y + 2,
            tr!(
                "очередь закончится на этом треке",
                "the queue ends with this track",
                "navbat şu trek bilan tugaydi"
            ),
            r.width,
            fg(p.faint),
        );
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::{Scene, SnapshotOptions, snapshot_app};
    use crate::theme::Rgb;

    fn lum(c: ratatui::style::Color) -> f32 {
        match c {
            ratatui::style::Color::Rgb(r, g, b) => crate::theme::luminance(Rgb(r, g, b)),
            _ => 0.0,
        }
    }

    /// The rain stays in the side margins, two cells clear of the content
    /// block and off the status line, and every visible drop is a contiguous
    /// vertical streak whose head is brighter than its tail.
    #[test]
    fn rain_is_vertical_streams_in_the_margins() {
        for (w, h) in [(120u16, 36u16), (100, 30), (160, 45)] {
            let area = Rect::new(0, 0, w, h);
            let app = snapshot_app(Scene::NowPlaying, SnapshotOptions::default());
            assert!(app.theme.fx() && app.is_playing());
            let m = margin(area, true);
            let (x0, right) = (area.x + m, area.right() - m);
            let mut drops: Vec<(u16, u16, f32)> = Vec::new(); // (x, y, luminance)
            for r in rain_rects(area, m) {
                let mut buf = Buffer::empty(area);
                rain(&app, &mut buf, r, &[]);
                for y in 0..h {
                    for x in 0..w {
                        let c = &buf[(x, y)];
                        if c.symbol() != " " {
                            drops.push((x, y, lum(c.fg)));
                        }
                    }
                }
            }
            assert!(drops.len() >= 8, "{w}x{h}: only {} rain cells", drops.len());
            for &(x, y, _) in &drops {
                assert!(x + 2 <= x0 || x >= right + 2, "{w}x{h}: rain at x={x} inside the content block");
                assert!(x >= 1 && x + 1 < w, "{w}x{h}: rain on the outer edge x={x}");
                assert!(y >= 1 && y + 2 < h, "{w}x{h}: rain at y={y} touches the status line");
            }
            // one contiguous streak per column, head (bottom) brighter than the tail
            let mut cols: Vec<u16> = drops.iter().map(|d| d.0).collect();
            cols.sort_unstable();
            cols.dedup();
            let mut long = 0;
            for cx in cols {
                let mut ys: Vec<(u16, f32)> =
                    drops.iter().filter(|d| d.0 == cx).map(|d| (d.1, d.2)).collect();
                ys.sort_by_key(|d| d.0);
                for pair in ys.windows(2) {
                    assert_eq!(pair[1].0, pair[0].0 + 1, "{w}x{h}: column {cx} has a gap");
                    assert!(pair[1].1 >= pair[0].1 - 1e-3, "{w}x{h}: column {cx} does not fade upward");
                }
                if ys.len() >= 4 {
                    long += 1;
                    let (head, tail) = (ys[ys.len() - 1].1, ys[0].1);
                    assert!(head > tail * 2.0, "{w}x{h}: head is not bright: {head} vs {tail}");
                }
            }
            assert!(long >= 2, "{w}x{h}: streaks are too short");
        }
    }

    #[test]
    fn distance_is_chebyshev() {
        let r = Rect::new(10, 10, 4, 2); // x 10..=13, y 10..=11
        assert_eq!(distance(r, 11, 11), 0);
        assert_eq!(distance(r, 9, 10), 1);
        assert_eq!(distance(r, 14, 12), 1);
        assert_eq!(distance(r, 8, 8), 2);
        assert_eq!(distance(r, 16, 11), 3);
        assert_eq!(distance(r, 0, 0), 10);
    }

    /// Over many frames, no glyph outside the content zones may sit within
    /// [`RAIN_CLEARANCE`] cells of a zone (cover, title, artist, lyrics / up
    /// next, spectrum, progress, controls, header). The status line is chrome
    /// of its own and is not checked. Also checks the rain is actually drawn.
    #[test]
    fn rain_keeps_its_distance_from_content() {
        for (w, h) in [(120u16, 36u16), (100, 30), (160, 45)] {
            let area = Rect::new(0, 0, w, h);
            let mut app = snapshot_app(Scene::NowPlaying, SnapshotOptions::default());
            let m = margin(area, app.theme.fx());
            let mut rain_cells = 0usize;
            for step in 0..240 {
                app.t = 3.0 + step as f64 * 0.137;
                let mut buf = Buffer::empty(area);
                crate::ui::draw(&mut app, &mut buf);
                let mut scratch = Buffer::empty(area);
                let zones = draw_content(&mut app, &mut scratch, area, m);
                for &(name, r) in &zones {
                    assert!(r.width > 0 && r.height > 0, "{w}x{h}: empty zone {name}");
                }
                for y in 0..h - 1 {
                    for x in 0..w {
                        let c = &buf[(x, y)];
                        if c.symbol() == " " || zones.iter().any(|&(_, r)| distance(r, x, y) == 0) {
                            continue;
                        }
                        let sym = c.symbol().chars().next().unwrap_or(' ');
                        if RAIN_CHARS.contains(&sym) {
                            rain_cells += 1;
                        }
                        for &(name, r) in &zones {
                            assert!(
                                distance(r, x, y) > RAIN_CLEARANCE,
                                "{w}x{h} t={:.2}: {:?} at ({x},{y}) is {} cell(s) from {name} {r:?}",
                                app.t,
                                c.symbol(),
                                distance(r, x, y)
                            );
                        }
                    }
                }
            }
            assert!(rain_cells > 100, "{w}x{h}: rain barely visible ({rain_cells} cells)");
        }
    }

    /// `cargo test -p navo-tui --lib nowplaying::tests::dump -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn dump() {
        for (w, h) in [(120u16, 36u16), (100, 30), (160, 45)] {
            let mut app = snapshot_app(Scene::NowPlaying, SnapshotOptions::default());
            let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
            crate::ui::draw(&mut app, &mut buf);
            let mut s = String::new();
            for y in 0..h {
                for x in 0..w {
                    s.push_str(buf[(x, y)].symbol());
                }
                s.push('\n');
            }
            eprintln!("--- {w}x{h}\n{s}");
        }
    }
}
