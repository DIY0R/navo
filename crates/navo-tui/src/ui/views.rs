//! Main-pane views: track lists, playlists, queue, wave, lyrics, search.

use super::widgets::{self, bold, fg, put, put_center, put_right, spans};
use super::{sel_strength, sync_list};
use crate::app::{App, Hit, ListKey, ListState, Load, Pane, SearchRow};
use crate::text;
use crate::theme::{self, Rgb};
use navo_core::{PlayState, Track, format_duration};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

/// Inner content rectangle of the main pane (side padding, one row of air on top).
fn inner(r: Rect) -> Rect {
    Rect::new(r.x + 2, r.y + 1, r.width.saturating_sub(4), r.height.saturating_sub(1))
}

/// "Title   subtitle" heading. Returns the next free row.
fn heading(buf: &mut Buffer, r: Rect, title: &str, sub: &str) -> u16 {
    let x = put(buf, r.x, r.y, title, r.width, bold(theme::FG));
    if !sub.is_empty() {
        put(buf, x + 3, r.y, sub, r.right().saturating_sub(x + 3), fg(theme::FAINT));
    }
    r.y + 2
}

fn empty_state(buf: &mut Buffer, r: Rect, line: &str, key: Option<(&str, &str)>) {
    if r.height == 0 {
        return;
    }
    let y = r.y + r.height.saturating_sub(2) / 2;
    put_center(buf, r, y, line, fg(theme::MUTED));
    if let Some((k, l)) = key {
        let parts = [(k, fg(theme::MUTED)), (" — ", fg(theme::FAINT)), (l, fg(theme::FAINT))];
        let w = widgets::spans_width(&parts);
        let x = r.x + r.width.saturating_sub(w) / 2;
        spans(buf, x, y + 1, r.right(), &parts);
    }
}

struct Cols {
    title: (u16, u16),
    artist: (u16, u16),
    album: (u16, u16),
    like: u16,
    dur: u16,
}

fn columns(w: u16, album: bool) -> Cols {
    let idx = 5;
    let dur_w = 6;
    let like_w = 3;
    let rest = w.saturating_sub(idx + dur_w + like_w);
    let gap = 2;
    let (tw, aw, bw) = if album {
        let t = rest * 40 / 100;
        let a = rest * 28 / 100;
        (t, a, rest.saturating_sub(t + a))
    } else {
        let t = rest * 56 / 100;
        (t, rest - t, 0)
    };
    let tx = idx;
    let ax = tx + tw;
    let bx = ax + aw;
    Cols {
        title: (tx, tw.saturating_sub(gap)),
        artist: (ax, aw.saturating_sub(gap)),
        album: (bx, bw.saturating_sub(gap)),
        like: bx + bw,
        dur: w,
    }
}

/// The classic track table. `area` covers header + rows.
fn track_table(app: &mut App, buf: &mut Buffer, area: Rect, tracks: &[Track], header: bool) {
    let show_album = area.width >= 76;
    let c = columns(area.width, show_album);
    let mut y = area.y;
    if header {
        let st = fg(theme::FAINT);
        put(buf, area.x + c.title.0, y, "Название", c.title.1, st);
        put(buf, area.x + c.artist.0, y, "Исполнитель", c.artist.1, st);
        if show_album {
            put(buf, area.x + c.album.0, y, "Альбом", c.album.1, st);
        }
        put_right(buf, area.x + c.dur, y, "Время", st);
        y += 1;
    }
    let height = area.bottom().saturating_sub(y) as usize;
    let ls = sync_list(app, height, tracks.len());
    let focus = app.focus == Pane::Main;
    let now_key = app.now.as_ref().map(Track::key);
    let playing = app.snap.state == PlayState::Playing;
    let spectrum = app.spectrum.clone();
    for (row, (i, t)) in tracks.iter().enumerate().skip(ls.offset).take(height).enumerate() {
        let ry = y + row as u16;
        let s = sel_strength(&ls, i, app.t);
        if s > 0.02 {
            let k = if focus { s } else { s * 0.45 };
            widgets::tint(buf, Rect::new(area.x - 1, ry, area.width + 2, 1), app.theme.selection_bg(k));
        }
        let is_now = now_key.as_deref() == Some(&t.key());
        let selected = i == ls.sel && focus;
        // index / now-playing marker
        if is_now {
            if playing {
                widgets::mini_eq(buf, area.x + 1, ry, &spectrum, &app.theme);
            } else {
                put(buf, area.x + 2, ry, app.icons.playing, 2, fg(app.theme.accent));
            }
        } else {
            let n = (i + 1).to_string();
            put_right(buf, area.x + 3, ry, &n, fg(theme::FAINT));
        }
        let title_st = if is_now {
            bold(app.theme.accent)
        } else if selected {
            bold(theme::FG)
        } else if !t.available {
            fg(theme::FAINT)
        } else {
            fg(theme::FG)
        };
        let mut tx = put(buf, area.x + c.title.0, ry, &t.title, c.title.1, title_st);
        if let Some(v) = t.version.as_deref().filter(|v| !v.is_empty()) {
            let room = (area.x + c.title.0 + c.title.1).saturating_sub(tx + 1);
            if room > 3 {
                tx = put(buf, tx + 1, ry, v, room, fg(theme::FAINT));
            }
        }
        let _ = tx;
        put(buf, area.x + c.artist.0, ry, &t.artist_line(), c.artist.1, fg(theme::MUTED));
        if show_album {
            let al = t.album.as_ref().map_or("—", |a| a.title.as_str());
            put(buf, area.x + c.album.0, ry, al, c.album.1, fg(theme::FAINT));
        }
        if t.liked == Some(true) {
            put(buf, area.x + c.like, ry, app.icons.heart, 1, fg(theme::FAINT));
        }
        put_right(buf, area.x + c.dur, ry, &format_duration(t.duration()), fg(theme::FAINT));
        app.hits.push((Rect::new(area.x, ry, area.width, 1), Hit::Row(i)));
    }
}

fn skeleton(buf: &mut Buffer, area: Rect, rows: u16) {
    let c = columns(area.width, area.width >= 76);
    let cols = [(1, 2), c.title, c.artist, c.album, (c.dur - 4, 4)];
    for r in 0..rows.min(area.height) {
        widgets::skeleton_row(buf, area.x, area.y + r, &cols, r as usize);
    }
}

// ---------------------------------------------------------------- tracks

pub fn tracks(app: &mut App, buf: &mut Buffer, r: Rect) {
    let r = inner(r);
    let crate::app::View::Tracks(key) = app.view.clone() else { return };
    let title = app
        .prov()
        .titles
        .get(&key)
        .cloned()
        .unwrap_or_else(|| if key == ListKey::Liked { "Любимое".into() } else { "—".into() });
    let state = app.prov().lists.get(&key).cloned().unwrap_or(Load::Loading);
    let sub = match &state {
        Load::Ready(t) => text::count_tracks(t.len()),
        Load::Loading | Load::Idle => widgets::spinner(app.t).to_string(),
        Load::Failed(_) => String::new(),
    };
    let y = heading(buf, r, &title, &sub);
    let body = Rect::new(r.x, y, r.width, r.bottom().saturating_sub(y));
    match state {
        Load::Ready(t) if t.is_empty() => empty_state(buf, body, "Здесь пока пусто", None),
        Load::Ready(t) => track_table(app, buf, body, &t, true),
        Load::Failed(e) => {
            empty_state(buf, body, &format!("Не удалось загрузить: {e}"), Some(("Enter", "повторить")))
        }
        _ => {
            skeleton(buf, Rect::new(body.x, body.y + 1, body.width, body.height.saturating_sub(1)), 14);
        }
    }
}

// ---------------------------------------------------------------- playlists

pub fn playlists(app: &mut App, buf: &mut Buffer, r: Rect) {
    let r = inner(r);
    let state = app.prov().playlists.clone();
    let sub = match &state {
        Load::Ready(p) => {
            let n = p.len() as u64;
            format!("{} {}", text::thousands(n), text::plural(n, "плейлист", "плейлиста", "плейлистов"))
        }
        Load::Failed(_) => String::new(),
        _ => widgets::spinner(app.t).to_string(),
    };
    let y = heading(buf, r, "Плейлисты", &sub);
    let body = Rect::new(r.x, y, r.width, r.bottom().saturating_sub(y));
    let pls = match state {
        Load::Ready(p) if p.is_empty() => return empty_state(buf, body, "Плейлистов пока нет", None),
        Load::Ready(p) => p,
        Load::Failed(e) => return empty_state(buf, body, &format!("Не удалось загрузить: {e}"), None),
        _ => return skeleton(buf, body, 6),
    };
    // two rows per playlist: cover swatch + title / description
    let per = 3u16;
    let height = (body.height / per) as usize;
    let ls = sync_list(app, height, pls.len());
    let focus = app.focus == Pane::Main;
    for (row, (i, p)) in pls.iter().enumerate().skip(ls.offset).take(height).enumerate() {
        let ry = body.y + row as u16 * per;
        let s = sel_strength(&ls, i, app.t);
        if s > 0.02 {
            let k = if focus { s } else { s * 0.45 };
            widgets::tint(buf, Rect::new(body.x - 1, ry, body.width + 2, 2), app.theme.selection_bg(k));
        }
        super::cover(app, buf, Rect::new(body.x, ry, 4, 2), p.cover_url.as_deref(), 0.8);
        let tx = body.x + 6;
        let st = if i == ls.sel && focus { bold(theme::FG) } else { fg(theme::FG) };
        put(buf, tx, ry, &p.title, body.right().saturating_sub(tx + 14), st);
        let desc = p.description.clone().filter(|d| !d.is_empty()).unwrap_or_else(|| "—".into());
        put(buf, tx, ry + 1, &desc, body.right().saturating_sub(tx + 14), fg(theme::MUTED));
        if let Some(n) = p.track_count {
            put_right(buf, body.right(), ry, &text::count_tracks(n as usize), fg(theme::FAINT));
        }
        app.hits.push((Rect::new(body.x, ry, body.width, 2), Hit::Row(i)));
    }
}

// ---------------------------------------------------------------- queue

pub fn queue(app: &mut App, buf: &mut Buffer, r: Rect) {
    let r = inner(r);
    let sub = super::origin_label(app).unwrap_or_default();
    let y = heading(buf, r, "Очередь", &sub);
    let body = Rect::new(r.x, y, r.width, r.bottom().saturating_sub(y));
    if app.queue.is_empty() {
        return empty_state(buf, body, "Очередь пуста", Some(("Enter", "сыграть трек из списка")));
    }
    let tracks = app.queue.tracks().to_vec();
    track_table(app, buf, body, &tracks, true);
}

// ---------------------------------------------------------------- wave

pub fn wave(app: &mut App, buf: &mut Buffer, r: Rect) {
    let r = inner(r);
    let y = heading(buf, r, "Моя волна", "");
    put(buf, r.x, y - 1, "Бесконечный поток музыки под ваше настроение", r.width, fg(theme::MUTED));
    let wave_h = 7u16.min(r.height.saturating_sub(8));
    let wy = y + 1;
    if wave_h >= 3 {
        draw_wave(app, buf, Rect::new(r.x, wy, r.width, wave_h));
    }
    let ly = wy + wave_h + 1;
    let body = Rect::new(r.x, ly, r.width, r.bottom().saturating_sub(ly));
    let active =
        app.queue.is_wave() && app.queue.tracks().first().is_some_and(|t| t.provider == app.prov().kind);
    if !active {
        let parts = [("Enter", fg(theme::FG)), (" — включить волну", fg(theme::FAINT))];
        let w = widgets::spans_width(&parts);
        spans(buf, body.x + body.width.saturating_sub(w) / 2, body.y + 1, body.right(), &parts);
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
    let layers = [(0.35f32, 1.3f32, 0.7f32), (0.6, 2.1, 1.9), (1.0, 1.0, 0.0)];
    for (li, (amp_k, freq, phase)) in layers.iter().enumerate() {
        let amp = (0.22 + energy * 0.55) * amp_k;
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
    let shades = [app.theme.accent_dim(0.35), app.theme.accent_dim(0.6), app.theme.accent];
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

pub fn lyrics(app: &mut App, buf: &mut Buffer, r: Rect) {
    let r = inner(r);
    let sub = app.now.as_ref().map(|t| format!("{} — {}", t.title, t.artist_line())).unwrap_or_default();
    let y = heading(buf, r, "Текст", &sub);
    let body = Rect::new(r.x + 2, y, r.width.saturating_sub(2), r.bottom().saturating_sub(y));
    lyrics_body(app, buf, body, false);
}

/// Lyrics with the current line highlighted, scrolled smoothly. Shared with
/// the full-screen view.
pub fn lyrics_body(app: &App, buf: &mut Buffer, body: Rect, centered: bool) {
    if app.now.is_none() {
        return empty_state(buf, body, "Ничего не играет", Some(("Enter", "сыграть трек")));
    }
    let lyr = match app.current_lyrics() {
        Some(Load::Ready(Some(l))) if !l.lines.is_empty() => l.clone(),
        Some(Load::Loading) => {
            put_center(buf, body, body.y + body.height / 2, widgets::spinner(app.t), fg(theme::FAINT));
            return;
        }
        Some(Load::Failed(e)) => return empty_state(buf, body, &format!("Текст недоступен: {e}"), None),
        _ => return empty_state(buf, body, "Для этого трека нет текста", None),
    };
    let anchor = body.y + body.height * 2 / 5;
    let cur = lyr.line_at(app.pos);
    let scroll = if lyr.synced { app.lyric_scroll } else { app.lyric_scroll.min(lyr.lines.len() as f32) };
    let base = if lyr.synced { anchor as f32 } else { body.y as f32 };
    for (i, line) in lyr.lines.iter().enumerate() {
        let yf = base + (i as f32 - scroll);
        let y = yf.round() as i32;
        if y < body.y as i32 || y >= body.bottom() as i32 {
            continue;
        }
        let y = y as u16;
        let style = if !lyr.synced {
            fg(theme::MUTED)
        } else {
            match cur {
                Some(c) if c == i => bold(theme::FG),
                Some(c) if i == c + 1 => fg(theme::MUTED),
                Some(c) if i < c => fg(theme::FAINT.mix(theme::LINE, 0.35)),
                None if i == 0 => fg(theme::MUTED),
                _ => fg(theme::FAINT),
            }
        };
        let text_s = if line.text.is_empty() { "♪" } else { line.text.as_str() };
        if centered {
            put_center(buf, body, y, &text::truncate(text_s, body.width as usize), style);
        } else {
            put(buf, body.x, y, text_s, body.width, style);
        }
    }
    if let Some(src) = &lyr.source
        && body.height > 6
    {
        let s = format!("Текст: {src}");
        if centered {
            put_center(buf, body, body.bottom() - 1, &s, fg(theme::LINE.mix(theme::FAINT, 0.6)));
        } else {
            put(buf, body.x, body.bottom() - 1, &s, body.width, fg(theme::LINE.mix(theme::FAINT, 0.6)));
        }
    }
}

// ---------------------------------------------------------------- search

pub fn search(app: &mut App, buf: &mut Buffer, r: Rect) {
    let r = inner(r);
    let (query, editing, results, shown) = {
        let s = &app.prov().search;
        (s.query.clone(), s.editing, s.results.clone(), s.shown.clone())
    };
    // input line
    let ic = app.icons.search;
    let x = put(buf, r.x, r.y, ic, 2, fg(if editing { app.theme.accent } else { theme::FAINT })) + 1;
    let after = if query.is_empty() && !editing {
        put(buf, x, r.y, "Поиск", r.width, fg(theme::FAINT))
    } else if query.is_empty() {
        put(buf, x + 1, r.y, "Трек, альбом или исполнитель", r.width, fg(theme::FAINT));
        x
    } else {
        put(buf, x, r.y, &query, r.width.saturating_sub(4), bold(theme::FG))
    };
    if editing {
        // a quiet caret
        if let Some(c) = buf.cell_mut((after, r.y)) {
            c.set_char('▏').set_fg(app.theme.accent.color());
        }
    }
    let line_y = r.y + 1;
    for i in 0..r.width {
        if let Some(c) = buf.cell_mut((r.x + i, line_y)) {
            c.set_char('─').set_fg(if editing {
                app.theme.accent_dim(0.5).color()
            } else {
                theme::LINE.color()
            });
        }
    }
    let body = Rect::new(r.x, line_y + 2, r.width, r.bottom().saturating_sub(line_y + 2));
    let res = match results {
        Load::Idle => {
            return empty_state(buf, body, "Найдите любимую музыку", Some(("Enter", "искать")));
        }
        Load::Loading => return skeleton(buf, body, 8),
        Load::Failed(e) => return empty_state(buf, body, &format!("Поиск не удался: {e}"), None),
        Load::Ready(r) => r,
    };
    if res.is_empty() {
        return empty_state(buf, body, &format!("Ничего не нашлось по запросу «{shown}»"), None);
    }
    let rows = app.search_rows();
    let ls: ListState = sync_list(app, body.height as usize, rows.len());
    let focus = app.focus == Pane::Main && !editing;
    let now_key = app.now.as_ref().map(Track::key);
    let mut y = body.y;
    let mut last_group = None;
    let c = columns(body.width, body.width >= 76);
    for (i, row) in rows.iter().enumerate() {
        let group = match row {
            SearchRow::Track(_) => "Треки",
            SearchRow::Album(_) => "Альбомы",
            SearchRow::Artist(_) => "Исполнители",
            SearchRow::Playlist(_) => "Плейлисты",
        };
        if last_group != Some(group) {
            if last_group.is_some() {
                y += 1;
            }
            if y >= body.bottom() {
                break;
            }
            put(buf, body.x, y, group, body.width, bold(theme::MUTED));
            y += 1;
            last_group = Some(group);
        }
        if y >= body.bottom() {
            break;
        }
        let s = sel_strength(&ls, i, app.t);
        if s > 0.02 && focus {
            widgets::tint(buf, Rect::new(body.x - 1, y, body.width + 2, 1), app.theme.selection_bg(s));
        }
        let sel = focus && i == ls.sel;
        let main_st = if sel { bold(theme::FG) } else { fg(theme::FG) };
        match *row {
            SearchRow::Track(ti) => {
                let t = &res.tracks[ti];
                let st = if now_key.as_deref() == Some(&t.key()) { bold(app.theme.accent) } else { main_st };
                put(buf, body.x + c.title.0, y, &t.title, c.title.1, st);
                put(buf, body.x + c.artist.0, y, &t.artist_line(), c.artist.1, fg(theme::MUTED));
                if c.album.1 > 0 {
                    let al = t.album.as_ref().map_or("—", |a| a.title.as_str());
                    put(buf, body.x + c.album.0, y, al, c.album.1, fg(theme::FAINT));
                }
                put_right(buf, body.x + c.dur, y, &format_duration(t.duration()), fg(theme::FAINT));
            }
            SearchRow::Album(ai) => {
                let a = &res.albums[ai];
                put(buf, body.x + c.title.0, y, &a.title, c.title.1, main_st);
                let artists = a.artists.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(", ");
                put(buf, body.x + c.artist.0, y, &artists, c.artist.1, fg(theme::MUTED));
                let year = a.year.map_or("—".to_string(), |y| y.to_string());
                put_right(buf, body.x + c.dur, y, &year, fg(theme::FAINT));
            }
            SearchRow::Artist(ai) => {
                let a = &res.artists[ai];
                put(buf, body.x + c.title.0, y, &a.name, c.title.1, main_st);
                put(buf, body.x + c.artist.0, y, &a.genres.join(", "), c.artist.1, fg(theme::FAINT));
            }
            SearchRow::Playlist(pi) => {
                let p = &res.playlists[pi];
                put(buf, body.x + c.title.0, y, &p.title, c.title.1, main_st);
                let owner = p.owner.clone().unwrap_or_else(|| "—".into());
                put(buf, body.x + c.artist.0, y, &owner, c.artist.1, fg(theme::MUTED));
                if let Some(n) = p.track_count {
                    put_right(buf, body.x + c.dur, y, &text::count_tracks(n as usize), fg(theme::FAINT));
                }
            }
        }
        app.hits.push((Rect::new(body.x, y, body.width, 1), Hit::Row(i)));
        y += 1;
    }
    let _ = Rgb(0, 0, 0);
}
