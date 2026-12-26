//! Main-pane views: track lists, playlists, queue, wave, lyrics, search.
//!
//! Track rows come in two densities: *comfortable* (two lines, a 4×2 cover
//! thumbnail where the index column used to be, artist under the title) and
//! *compact* (the classic one-line table with `[07]`-style indices).

use super::widgets::{self, bold, cell, fg, put, put_center, put_right, spans};
use super::{sel_strength, sync_list};
use crate::app::{App, Hit, ListKey, ListState, Load, Pane, SearchRow};
use crate::text;
use crate::theme::Rgb;
use navo_core::{Track, format_duration};
use navo_core::{tr, trf};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

/// Inner content rectangle of the main pane (side padding, one row of air on top).
fn inner(r: Rect) -> Rect {
    Rect::new(r.x + 3, r.y + 1, r.width.saturating_sub(6), r.height.saturating_sub(1))
}

fn empty_state(app: &App, buf: &mut Buffer, r: Rect, line: &str, key: Option<(&str, &str)>) {
    let p = app.theme.pal;
    if r.height == 0 {
        return;
    }
    let y = r.y + r.height.saturating_sub(2) / 2;
    put_center(buf, r, y, line, fg(p.muted));
    if let Some((k, l)) = key {
        let w = widgets::keycap_width(k, l);
        let x = r.x + r.width.saturating_sub(w) / 2;
        widgets::keycap(buf, x, y + 1, r.right(), k, l, &app.theme);
    }
}

/// Column layout of a track row (offsets relative to the row's x).
struct Cols {
    /// Index / thumbnail column width including the gap.
    idx: u16,
    title: (u16, u16),
    artist: (u16, u16),
    album: (u16, u16),
    like: u16,
    dur: u16,
}

fn columns(w: u16, album: bool, comfortable: bool, total: usize) -> Cols {
    let idx = if comfortable { 6 } else { text::index(0, total).len() as u16 + 3 };
    let dur_w = 6;
    let like_w = if comfortable { 0 } else { 3 };
    let rest = w.saturating_sub(idx + dur_w + like_w);
    let gap = 2;
    let (tw, aw, bw) = match (album, comfortable) {
        (true, true) => {
            let t = rest * 58 / 100;
            (t, 0, rest.saturating_sub(t))
        }
        (false, true) => (rest, 0, 0),
        (true, false) => {
            let t = rest * 40 / 100;
            let a = rest * 28 / 100;
            (t, a, rest.saturating_sub(t + a))
        }
        (false, false) => {
            let t = rest * 56 / 100;
            (t, rest - t, 0)
        }
    };
    let tx = idx;
    let ax = tx + tw;
    let bx = ax + aw;
    Cols {
        idx,
        title: (tx, tw.saturating_sub(gap)),
        artist: (ax, aw.saturating_sub(gap)),
        album: (bx, bw.saturating_sub(gap)),
        like: bx + bw,
        dur: w,
    }
}

/// Column headers (lowercase, faint). Returns the next row.
fn table_header(
    app: &App,
    buf: &mut Buffer,
    area: Rect,
    c: &Cols,
    show_album: bool,
    comfortable: bool,
) -> u16 {
    let p = app.theme.pal;
    let st = fg(p.faint);
    let y = area.y;
    put(buf, area.x + c.title.0, y, tr!("название", "title", "nomi"), c.title.1, st);
    if !comfortable {
        put(buf, area.x + c.artist.0, y, tr!("исполнитель", "artist", "ijroçi"), c.artist.1, st);
    }
    if show_album {
        put(buf, area.x + c.album.0, y, tr!("альбом", "album", "albom"), c.album.1, st);
    }
    put_right(buf, area.x + c.dur, y, tr!("время", "time", "vaqt"), st);
    y + 1
}

/// Markers shown next to a track: liked, explicit, unavailable.
fn markers(app: &App, buf: &mut Buffer, x: u16, y: u16, max: u16, t: &Track) -> u16 {
    let p = app.theme.pal;
    let mut cx = x;
    let in_liked = matches!(app.view, crate::app::View::Tracks(ListKey::Liked));
    if t.liked == Some(true) && !in_liked {
        cx = put(
            buf,
            cx,
            y,
            if app.text_icons() { app.icons.heart } else { "♥" },
            2,
            fg(p.secondary.mix(p.muted, 0.4)),
        ) + 1;
    }
    let removed = tr!("убрано", "removed", "olindi");
    let rw = text::width(removed) as u16;
    if in_liked && t.liked == Some(false) && cx + rw < x + max {
        cx = put(buf, cx, y, removed, rw, fg(p.faint)) + 1;
    }
    if t.explicit && cx + 2 <= x + max {
        cx = put(buf, cx, y, "E", 1, fg(p.faint)) + 2;
    }
    let unavailable = tr!("недоступен", "unavailable", "mavjud emas");
    let uw = text::width(unavailable) as u16;
    if !t.available && cx + uw <= x + max {
        cx = put(buf, cx, y, unavailable, uw, fg(p.faint)) + 1;
    }
    cx
}

/// The track table. `area` covers header + rows. Two lines per row when
/// comfortable (and tall enough), one otherwise.
fn track_table(app: &mut App, buf: &mut Buffer, area: Rect, tracks: &[Track], header: bool) {
    let p = app.theme.pal;
    let comfortable = app.comfortable() && area.height >= 8;
    let show_album = area.width >= 76;
    let c = columns(area.width, show_album, comfortable, tracks.len());
    let mut y = area.y;
    if header {
        y = table_header(app, buf, area, &c, show_album, comfortable);
    }
    let rh: u16 = if comfortable { 2 } else { 1 };
    let height = (area.bottom().saturating_sub(y) / rh) as usize;
    let ls = sync_list(app, height, tracks.len());
    let focus = app.focus == Pane::Main;
    let now_id = app.now.as_ref().map(|t| (t.provider, t.id.clone()));
    let playing = app.is_playing();
    let spectrum = app.spectrum.clone();
    let t = app.t;
    let in_liked = matches!(app.view, crate::app::View::Tracks(ListKey::Liked));
    for (row, (i, tr)) in tracks.iter().enumerate().skip(ls.offset).take(height).enumerate() {
        let ry = y + row as u16 * rh;
        let s = sel_strength(&ls, i, t);
        if s > 0.02 {
            let k = if focus { s } else { s * 0.45 };
            widgets::selection(
                buf,
                Rect::new(area.x.saturating_sub(1), ry, area.width + 2, rh),
                k,
                focus,
                &app.theme,
            );
        }
        let is_now = now_id.as_ref().is_some_and(|(p, id)| *p == tr.provider && *id == tr.id);
        let selected = i == ls.sel && focus;
        // unliked while «Любимое» is open: the row stays, struck out, until
        // the list is opened again (a second `l` brings the like back)
        let unliked = in_liked && tr.liked == Some(false);
        let mut title_st = if is_now {
            bold(app.theme.accent)
        } else if selected {
            bold(p.text)
        } else if !tr.available || unliked {
            fg(p.faint)
        } else {
            fg(p.text)
        };
        if unliked {
            title_st = title_st.add_modifier(Modifier::CROSSED_OUT);
        }
        if comfortable {
            super::thumb(app, buf, Rect::new(area.x, ry, 4, 2), tr.cover_url.as_deref());
        }
        // index / now-playing marker
        let idx_right = (area.x + c.idx).saturating_sub(2);
        let (mark_x, mark_y) = if comfortable {
            ((area.x + c.dur).saturating_sub(3), ry + 1)
        } else {
            (idx_right.saturating_sub(3), ry)
        };
        if is_now {
            if playing {
                widgets::mini_eq(buf, mark_x, mark_y, &spectrum, &app.theme);
            } else {
                widgets::paused_mark(buf, mark_x, mark_y, &app.theme);
            }
        } else if comfortable {
            put_right(
                buf,
                area.x + c.dur,
                ry + 1,
                &text::index(i, tracks.len()),
                fg(p.line.mix(p.faint, 0.75)),
            );
        } else {
            put_right(buf, idx_right, ry, &text::index(i, tracks.len()), fg(p.faint));
        }
        let mut tx = put(buf, area.x + c.title.0, ry, &tr.title, c.title.1, title_st);
        if let Some(v) = tr.version.as_deref().filter(|v| !v.is_empty()) {
            let room = (area.x + c.title.0 + c.title.1).saturating_sub(tx + 1);
            if room > 3 {
                tx = put(buf, tx + 1, ry, v, room, fg(p.faint));
            }
        }
        let _ = tx;
        if comfortable {
            put(buf, area.x + c.title.0, ry + 1, &tr.artist_line(), c.title.1, fg(p.muted));
            if show_album {
                let al = tr.album.as_ref().map_or("—", |a| a.title.as_str());
                put(buf, area.x + c.album.0, ry, al, c.album.1, fg(p.faint));
                markers(app, buf, area.x + c.album.0, ry + 1, c.album.1, tr);
            } else {
                markers(app, buf, (area.x + c.dur).saturating_sub(14), ry + 1, 10, tr);
            }
        } else {
            put(buf, area.x + c.artist.0, ry, &tr.artist_line(), c.artist.1, fg(p.muted));
            if show_album {
                let al = tr.album.as_ref().map_or("—", |a| a.title.as_str());
                put(buf, area.x + c.album.0, ry, al, c.album.1, fg(p.faint));
            }
            if tr.liked == Some(true) && !in_liked {
                put(
                    buf,
                    area.x + c.like,
                    ry,
                    if app.text_icons() { app.icons.heart } else { "♥" },
                    1,
                    fg(p.faint),
                );
            }
        }
        put_right(buf, area.x + c.dur, ry, &format_duration(tr.duration()), fg(p.faint));
        app.hits.push((Rect::new(area.x, ry, area.width, rh), Hit::Row(i)));
    }
}

fn skeleton(app: &App, buf: &mut Buffer, area: Rect, rows: u16) {
    let comfortable = app.comfortable() && area.height >= 8;
    let c = columns(area.width, area.width >= 76, comfortable, 40);
    let rh = if comfortable { 2 } else { 1 };
    for r in 0..rows.min(area.height / rh) {
        let y = area.y + r * rh;
        if comfortable {
            // thumbnail block + title line + artist line
            for dy in 0..2 {
                for dx in 0..4 {
                    cell(buf, area.x + dx, y + dy, '█', app.theme.pal.skeleton);
                }
            }
            let cols1 = [c.title, c.album, (c.dur.saturating_sub(4), 4)];
            let cols2 = [(c.title.0, c.title.1 * 2 / 3)];
            widgets::skeleton_row(buf, area.x, y, area.width, &cols1, r as usize, app.t, &app.theme);
            widgets::skeleton_row(buf, area.x, y + 1, area.width, &cols2, r as usize + 3, app.t, &app.theme);
        } else {
            let cols = [(1, 2), c.title, c.artist, c.album, (c.dur.saturating_sub(4), 4)];
            widgets::skeleton_row(buf, area.x, y, area.width, &cols, r as usize, app.t, &app.theme);
        }
    }
}

// ---------------------------------------------------------------- tracks

pub fn tracks(app: &mut App, buf: &mut Buffer, main: Rect) {
    let r = inner(main);
    let crate::app::View::Tracks(key) = app.view.clone() else { return };
    // «Любимое» in the current language, whatever was stored when it opened
    let title = if key == ListKey::Liked {
        tr!("любимое", "liked", "sevimlilar").to_string()
    } else {
        app.prov().titles.get(&key).cloned().unwrap_or_else(|| "—".into())
    };
    let state = app.prov().lists.get(&key).cloned().unwrap_or(Load::Loading);
    let sub = match &state {
        Load::Ready(t) => text::count_tracks(t.len()),
        Load::Loading | Load::Idle => widgets::spinner(app.t).to_string(),
        Load::Failed(_) => String::new(),
    };
    super::view_title(app, buf, main, &title, &sub);
    let body = Rect::new(r.x, r.y, r.width, r.height);
    match state {
        Load::Ready(t) if t.is_empty() => empty_state(
            app,
            buf,
            body,
            tr!("здесь пока пусто", "nothing here yet", "bu yerda hozirça böş"),
            None,
        ),
        Load::Ready(t) => track_table(app, buf, body, &t, true),
        Load::Failed(e) => empty_state(
            app,
            buf,
            body,
            &trf!("не удалось загрузить: {e}", "could not load: {e}", "yuklab bölmadi: {e}"),
            Some(("enter", tr!("повторить", "retry", "qaytalaş"))),
        ),
        _ => {
            skeleton(app, buf, Rect::new(body.x, body.y + 1, body.width, body.height.saturating_sub(1)), 14);
        }
    }
}

// ---------------------------------------------------------------- playlists

pub fn playlists(app: &mut App, buf: &mut Buffer, main: Rect) {
    let p = app.theme.pal;
    let r = inner(main);
    let state = app.prov().playlists.clone();
    let sub = match &state {
        Load::Ready(p) => {
            let n = p.len() as u64;
            text::count(n, ["плейлист", "плейлиста", "плейлистов"], ["playlist", "playlists"], "pleylist")
        }
        Load::Failed(_) => String::new(),
        _ => widgets::spinner(app.t).to_string(),
    };
    super::view_title(app, buf, main, tr!("плейлисты", "playlists", "pleylistlar"), &sub);
    let body = r;
    let pls = match state {
        Load::Ready(p) if p.is_empty() => {
            return empty_state(
                app,
                buf,
                body,
                tr!("плейлистов пока нет", "no playlists yet", "hozirça pleylistlar yöq"),
                None,
            );
        }
        Load::Ready(p) => p,
        Load::Failed(e) => {
            return empty_state(
                app,
                buf,
                body,
                &trf!("не удалось загрузить: {e}", "could not load: {e}", "yuklab bölmadi: {e}"),
                None,
            );
        }
        _ => return skeleton(app, buf, body, 6),
    };
    // three rows per playlist: cover swatch + title / description, one row of air
    let per = 3u16;
    let height = (body.height / per) as usize;
    let ls = sync_list(app, height, pls.len());
    let focus = app.focus == Pane::Main;
    for (row, (i, pl)) in pls.iter().enumerate().skip(ls.offset).take(height).enumerate() {
        let ry = body.y + row as u16 * per;
        let s = sel_strength(&ls, i, app.t);
        if s > 0.02 {
            let k = if focus { s } else { s * 0.45 };
            widgets::selection(
                buf,
                Rect::new(body.x.saturating_sub(1), ry, body.width + 2, 2),
                k,
                focus,
                &app.theme,
            );
        }
        super::thumb(app, buf, Rect::new(body.x, ry, 4, 2), pl.cover_url.as_deref());
        let tx = body.x + 6;
        let st = if i == ls.sel && focus { bold(p.text) } else { fg(p.text) };
        put(buf, tx, ry, &pl.title, body.right().saturating_sub(tx + 14), st);
        let desc = pl.description.clone().filter(|d| !d.is_empty()).unwrap_or_else(|| "—".into());
        put(buf, tx, ry + 1, &desc, body.right().saturating_sub(tx + 14), fg(p.muted));
        if let Some(n) = pl.track_count {
            put_right(buf, body.right(), ry, &text::count_tracks(n as usize), fg(p.faint));
        }
        put_right(buf, body.right(), ry + 1, &text::index(i, pls.len()), fg(p.line.mix(p.faint, 0.75)));
        app.hits.push((Rect::new(body.x, ry, body.width, 2), Hit::Row(i)));
    }
}

// ---------------------------------------------------------------- queue

pub fn queue(app: &mut App, buf: &mut Buffer, main: Rect) {
    let r = inner(main);
    let sub = super::origin_label(app).unwrap_or_default();
    super::view_title(app, buf, main, tr!("очередь", "queue", "navbat"), &sub);
    if app.queue.is_empty() {
        return empty_state(
            app,
            buf,
            r,
            tr!("очередь пуста", "the queue is empty", "navbat böş"),
            Some((
                "enter",
                tr!("сыграть трек из списка", "play a track from a list", "röyxatdan trek ijro etiş"),
            )),
        );
    }
    let tracks = app.queue.tracks().to_vec();
    track_table(app, buf, r, &tracks, true);
}

// ---------------------------------------------------------------- wave

pub fn wave(app: &mut App, buf: &mut Buffer, main: Rect) {
    let p = app.theme.pal;
    let r = inner(main);
    super::view_title(app, buf, main, tr!("моя волна", "my wave", "tölqinim"), "");
    put(
        buf,
        r.x,
        r.y,
        tr!(
            "бесконечный поток музыки под ваше настроение",
            "an endless stream of music for your mood",
            "kayfiyatingizga mos çeksiz musiqa oqimi"
        ),
        r.width,
        fg(p.muted),
    );
    let wave_h = 7u16.min(r.height.saturating_sub(8));
    let wy = r.y + 2;
    if wave_h >= 3 {
        draw_wave(app, buf, Rect::new(r.x, wy, r.width, wave_h));
    }
    let ly = wy + wave_h + 1;
    let body = Rect::new(r.x, ly, r.width, r.bottom().saturating_sub(ly));
    let active =
        app.queue.is_wave() && app.queue.tracks().first().is_some_and(|t| t.provider == app.prov().kind);
    if !active {
        let w = widgets::keycap_width("enter", tr!("включить волну", "start the wave", "tölqinni yoqiş"));
        widgets::keycap(
            buf,
            body.x + body.width.saturating_sub(w) / 2,
            body.y + 1,
            body.right(),
            "enter",
            tr!("включить волну", "start the wave", "tölqinni yoqiş"),
            &app.theme,
        );
        return;
    }
    let tracks = app.queue.tracks().to_vec();
    track_table(app, buf, body, &tracks, false);
}

/// Layered braille sine waves; amplitude follows the music. Static when
/// nothing plays (no idle animation).
fn draw_wave(app: &App, buf: &mut Buffer, area: Rect) {
    let w = area.width as usize * 2;
    let h = area.height as usize * 4;
    let energy: f32 = if app.is_playing() { app.spectrum.iter().take(16).sum::<f32>() / 16.0 } else { 0.0 };
    let t = if app.is_playing() { app.t } else { 0.0 };
    let mut grid = vec![0u8; area.width as usize * area.height as usize];
    let mut owner = vec![0usize; grid.len()];
    let layers = [(0.45f32, 1.3f32, 0.7f32), (0.7, 2.1, 1.9), (1.0, 1.0, 0.0)];
    for (li, (amp_k, freq, phase)) in layers.iter().enumerate() {
        let amp = (0.5 + energy * 0.45) * amp_k;
        let mut prev: Option<usize> = None;
        for dx in 0..w {
            let x = dx as f32 / w as f32;
            // soft envelope so the wave tapers at both ends
            let env = (x * std::f32::consts::PI).sin().powf(0.8);
            let v = (x * std::f32::consts::TAU * freq + phase + t as f32 * (0.8 + li as f32 * 0.35)).sin()
                * 0.75
                + (x * std::f32::consts::TAU * freq * 2.3 + phase * 1.7 - t as f32 * 0.6).sin() * 0.25;
            let yv = 0.5 - v * amp * env;
            let dy = (yv.clamp(0.0, 1.0) * (h - 1) as f32).round() as usize;
            let (lo, hi) = match prev {
                Some(p) if p.abs_diff(dy) > 1 => (p.min(dy), p.max(dy)),
                _ => (dy, dy),
            };
            for yy in lo..=hi {
                let idx = (yy / 4) * area.width as usize + dx / 2;
                grid[idx] |= widgets::braille_bit(dx % 2, yy % 4);
                owner[idx] = owner[idx].max(li);
            }
            prev = Some(dy);
        }
    }
    let th = &app.theme;
    let shades: [Rgb; 3] = if th.pal.is_neon() {
        [th.dim(th.pal.secondary, 0.45), th.dim(th.ramp(0.5), 0.75), th.pal.primary]
    } else {
        [th.accent_dim(0.35), th.accent_dim(0.6), th.accent]
    };
    for (i, bits) in grid.iter().enumerate() {
        if *bits == 0 {
            continue;
        }
        let (cx, cy) = ((i % area.width as usize) as u16, (i / area.width as usize) as u16);
        if let (Some(ch), Some(c)) =
            (char::from_u32(0x2800 + *bits as u32), buf.cell_mut((area.x + cx, area.y + cy)))
        {
            c.set_char(ch).set_fg(shades[owner[i]].color());
        }
    }
}

// ---------------------------------------------------------------- lyrics

pub fn lyrics(app: &mut App, buf: &mut Buffer, main: Rect) {
    let r = inner(main);
    let sub = app.now.as_ref().map(|t| format!("{} — {}", t.title, t.artist_line())).unwrap_or_default();
    super::view_title(app, buf, main, tr!("текст", "lyrics", "matn"), &sub);
    let body = Rect::new(r.x + 2, r.y + 1, r.width.saturating_sub(2), r.height.saturating_sub(1));
    lyrics_body(app, buf, body, false);
}

/// Lyrics with the current line highlighted, scrolled smoothly. Shared with
/// the full-screen view.
pub fn lyrics_body(app: &App, buf: &mut Buffer, body: Rect, centered: bool) {
    let p = app.theme.pal;
    if app.now.is_none() {
        return empty_state(
            app,
            buf,
            body,
            tr!("ничего не играет", "nothing playing", "heç narsa ijro etilmayapti"),
            Some(("enter", tr!("сыграть трек", "play a track", "trek ijro etiş"))),
        );
    }
    let lyr = match app.current_lyrics() {
        Some(Load::Ready(Some(l))) if !l.lines.is_empty() => l.clone(),
        Some(Load::Loading) => {
            put_center(buf, body, body.y + body.height / 2, widgets::spinner(app.t), fg(p.faint));
            return;
        }
        Some(Load::Failed(e)) => {
            return empty_state(
                app,
                buf,
                body,
                &trf!("текст недоступен: {e}", "lyrics unavailable: {e}", "matn mavjud emas: {e}"),
                None,
            );
        }
        _ => {
            return empty_state(
                app,
                buf,
                body,
                tr!("для этого трека нет текста", "no lyrics for this track", "bu trek uçun matn yöq"),
                None,
            );
        }
    };
    let anchor = body.y + body.height * 2 / 5;
    let cur = lyr.line_at(app.pos);
    let scroll = if lyr.synced { app.lyric_scroll } else { app.lyric_scroll.min(lyr.lines.len() as f32) };
    let base = if lyr.synced { anchor as f32 } else { body.y as f32 };
    let hot = p.ink;
    // The source credit owns the bottom row (plus a blank row above it), so
    // scrolled lyrics never run underneath it.
    let credit = lyr.source.as_ref().filter(|_| body.height > 6);
    let text_bottom = if credit.is_some() { body.bottom().saturating_sub(2) } else { body.bottom() };
    for (i, line) in lyr.lines.iter().enumerate() {
        let yf = base + (i as f32 - scroll);
        let y = yf.round() as i32;
        if y < body.y as i32 || y >= text_bottom as i32 {
            continue;
        }
        let y = y as u16;
        let style = if !lyr.synced {
            fg(p.muted)
        } else {
            match cur {
                Some(c) if c == i => bold(hot),
                Some(c) if i == c + 1 => fg(p.muted),
                Some(c) if i + 1 == c => fg(p.faint),
                Some(c) if i < c => fg(p.faint.mix(p.line, 0.5)),
                None if i == 0 => fg(p.muted),
                _ => fg(p.faint),
            }
        };
        let text_s = if line.text.is_empty() { "♪" } else { line.text.as_str() };
        if centered {
            put_center(buf, body, y, &text::truncate(text_s, body.width as usize), style);
        } else {
            if lyr.synced && cur == Some(i) {
                cell(buf, body.x.saturating_sub(2), y, '▌', hot);
            }
            put(buf, body.x, y, text_s, body.width, style);
        }
    }
    if let Some(src) = credit {
        let s = trf!("// текст: {src}", "// lyrics: {src}", "// matn: {src}");
        if centered {
            put_center(buf, body, body.bottom().saturating_sub(1), &s, fg(p.line.mix(p.faint, 0.6)));
        } else {
            put(buf, body.x, body.bottom().saturating_sub(1), &s, body.width, fg(p.line.mix(p.faint, 0.6)));
        }
    }
}

// ---------------------------------------------------------------- search

pub fn search(app: &mut App, buf: &mut Buffer, main: Rect) {
    let p = app.theme.pal;
    let r = inner(main);
    let (query, editing, results, shown) = {
        let s = &app.prov().search;
        (s.query.clone(), s.editing, s.results.clone(), s.shown.clone())
    };
    super::view_title(
        app,
        buf,
        main,
        tr!("поиск", "search", "qidiruv"),
        if shown.is_empty() { "" } else { tr!("результаты", "results", "natijalar") },
    );
    // input line
    let ic = if app.text_icons() { app.icons.search } else { "⌕" };
    let x = put(buf, r.x, r.y, ic, 2, fg(if editing { app.theme.accent } else { p.faint })) + 1;
    let after = if query.is_empty() && !editing {
        put(buf, x, r.y, tr!("поиск", "search", "qidiruv"), r.width, fg(p.faint))
    } else if query.is_empty() {
        put(
            buf,
            x + 1,
            r.y,
            tr!("трек, альбом или исполнитель", "track, album or artist", "trek, albom yoki ijroçi"),
            r.width,
            fg(p.faint),
        );
        x
    } else {
        put(buf, x, r.y, &query, r.width.saturating_sub(4), bold(p.text))
    };
    if editing {
        // a blinking caret
        let on = !app.theme.animations || (app.t * 2.0).fract() < 0.6;
        if on && let Some(c) = buf.cell_mut((after, r.y)) {
            c.set_char('▏').set_fg(app.theme.accent.color());
        }
    }
    let line_y = r.y + 1;
    let lc = if editing { app.theme.accent_dim(0.5) } else { p.line };
    widgets::hline(buf, r.x, line_y, r.width, lc);
    let body = Rect::new(r.x, line_y + 2, r.width, r.bottom().saturating_sub(line_y + 2));
    let res = match results {
        Load::Idle => {
            return empty_state(
                app,
                buf,
                body,
                tr!("найдите любимую музыку", "find the music you love", "sevimli musiqangizni toping"),
                Some(("enter", tr!("искать", "search", "qidiriş"))),
            );
        }
        Load::Loading => return skeleton(app, buf, body, 8),
        Load::Failed(e) => {
            return empty_state(
                app,
                buf,
                body,
                &trf!("поиск не удался: {e}", "search failed: {e}", "qidiruv bajarilmadi: {e}"),
                None,
            );
        }
        Load::Ready(r) => r,
    };
    if res.is_empty() {
        return empty_state(
            app,
            buf,
            body,
            &trf!(
                "ничего не нашлось по запросу «{shown}»",
                "nothing found for “{shown}”",
                "«{shown}» böyiça heç narsa topilmadi"
            ),
            None,
        );
    }
    let rows = app.search_rows();
    let comfortable = app.comfortable() && body.height >= 10;
    let rh: u16 = if comfortable { 2 } else { 1 };
    // layout rows into lines first (group headers take a line and a gap)
    let mut lines: Vec<(usize, u16)> = Vec::with_capacity(rows.len()); // (row, y offset)
    let mut heads: Vec<(u16, &'static str)> = Vec::new();
    let mut yoff = 0u16;
    let mut last_group = None;
    for (i, row) in rows.iter().enumerate() {
        let group = match row {
            SearchRow::Track(_) => tr!("треки", "tracks", "treklar"),
            SearchRow::Album(_) => tr!("альбомы", "albums", "albomlar"),
            SearchRow::Artist(_) => tr!("исполнители", "artists", "ijroçilar"),
            SearchRow::Playlist(_) => tr!("плейлисты", "playlists", "pleylistlar"),
        };
        if last_group != Some(group) {
            if last_group.is_some() {
                yoff += 1;
            }
            heads.push((yoff, group));
            yoff += 1;
            last_group = Some(group);
        }
        lines.push((i, yoff));
        yoff += rh;
    }
    let total = yoff;
    // scroll (in lines) so the selection stays visible
    let mut ls: ListState = sync_list(app, (body.height / rh) as usize, rows.len());
    let sel_y = lines.get(ls.sel).map_or(0, |l| l.1);
    let mut off = app.list_state().offset as u16;
    if sel_y < off + 1 {
        off = sel_y.saturating_sub(1);
    } else if sel_y + rh + 1 > off + body.height {
        off = (sel_y + rh + 1).saturating_sub(body.height);
    }
    off = off.min(total.saturating_sub(body.height));
    app.list_state_mut().offset = off as usize;
    ls.offset = off as usize;
    let focus = app.focus == Pane::Main && !editing;
    let now_id = app.now.as_ref().map(|t| (t.provider, t.id.clone()));
    let c = columns(body.width, body.width >= 76, comfortable, 20);
    for (yo, g) in &heads {
        if *yo < off || *yo - off >= body.height {
            continue;
        }
        widgets::section(buf, body.x, body.y + (*yo - off), body.width, g, &app.theme);
    }
    for (i, yo) in lines {
        if yo < off || yo - off + rh > body.height {
            continue;
        }
        let y = body.y + (yo - off);
        let s = sel_strength(&ls, i, app.t);
        if s > 0.02 && focus {
            widgets::selection(
                buf,
                Rect::new(body.x.saturating_sub(1), y, body.width + 2, rh),
                s,
                true,
                &app.theme,
            );
        }
        let sel = focus && i == ls.sel;
        let main_st = if sel { bold(p.text) } else { fg(p.text) };
        let row = rows[i];
        let thumb_url: Option<&str> = match row {
            SearchRow::Track(ti) => res.tracks[ti].cover_url.as_deref(),
            SearchRow::Album(ai) => res.albums[ai].cover_url.as_deref(),
            SearchRow::Artist(ai) => res.artists[ai].cover_url.as_deref(),
            SearchRow::Playlist(pi) => res.playlists[pi].cover_url.as_deref(),
        };
        if comfortable {
            let u = thumb_url.map(str::to_string);
            super::thumb(app, buf, Rect::new(body.x, y, 4, 2), u.as_deref());
        }
        let tx = body.x + c.title.0;
        let second: (String, Style);
        match row {
            SearchRow::Track(ti) => {
                let t = &res.tracks[ti];
                let is_now = now_id.as_ref().is_some_and(|(p, id)| *p == t.provider && *id == t.id);
                let st = if is_now { bold(app.theme.accent) } else { main_st };
                put(buf, tx, y, &t.title, c.title.1, st);
                second = (t.artist_line(), fg(p.muted));
                if c.album.1 > 0 {
                    let al = t.album.as_ref().map_or("—", |a| a.title.as_str());
                    put(buf, body.x + c.album.0, y, al, c.album.1, fg(p.faint));
                }
                put_right(buf, body.x + c.dur, y, &format_duration(t.duration()), fg(p.faint));
                if comfortable {
                    markers(app, buf, body.x + c.album.0, y + 1, c.album.1.max(10), t);
                }
            }
            SearchRow::Album(ai) => {
                let a = &res.albums[ai];
                put(buf, tx, y, &a.title, c.title.1, main_st);
                let artists = a.artists.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(", ");
                second = (artists, fg(p.muted));
                let year = a.year.map_or("—".to_string(), |y| y.to_string());
                put_right(buf, body.x + c.dur, y, &year, fg(p.faint));
            }
            SearchRow::Artist(ai) => {
                let a = &res.artists[ai];
                put(buf, tx, y, &a.name, c.title.1, main_st);
                second = (a.genres.join(", "), fg(p.faint));
            }
            SearchRow::Playlist(pi) => {
                let pl = &res.playlists[pi];
                put(buf, tx, y, &pl.title, c.title.1, main_st);
                second = (pl.owner.clone().unwrap_or_else(|| "—".into()), fg(p.muted));
                if let Some(n) = pl.track_count {
                    put_right(buf, body.x + c.dur, y, &text::count_tracks(n as usize), fg(p.faint));
                }
            }
        }
        if comfortable {
            put(buf, tx, y + 1, &second.0, c.title.1, second.1);
        } else {
            put(buf, body.x + c.artist.0, y, &second.0, c.artist.1, second.1);
        }
        app.hits.push((Rect::new(body.x, y, body.width, rh), Hit::Row(i)));
    }
    let _ = spans;
}
