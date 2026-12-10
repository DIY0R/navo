//! Rendering. `draw` is a pure function of [`App`] state (plus the clock in
//! `app.t`), so snapshots are deterministic.

pub mod bigfont;
mod help;
mod login;
mod nowplaying;
pub mod qr;
mod views;
pub mod widgets;

use crate::app::{App, ArtKind, Hit, ListState, Pane, SideItem, View};
use crate::art;
use crate::text;
use crate::theme::{self, Rgb};
use navo_core::{PlayState, RepeatMode, format_duration};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use widgets::{bold, fg, put, put_right, spans};

/// Draw the whole UI into `buf`.
pub fn draw(app: &mut App, buf: &mut Buffer) {
    app.hits.clear();
    let area = buf.area;
    widgets::fill(buf, area, app.theme.bg());
    if area.width < 60 || area.height < 18 {
        compact(app, buf, area);
        return;
    }
    if app.fullscreen {
        nowplaying::draw(app, buf, area);
    } else {
        let tall = area.height >= 24;
        let player_h: u16 = if tall { 5 } else { 3 };
        // header, hairline, body, hairline, (air), player, status
        header(app, buf, Rect::new(area.x, area.y, area.width, 1));
        widgets::hline(buf, area.x, area.y + 1, area.width);
        let bottom_chrome = 1 + u16::from(tall) + player_h + 1;
        let body_h = area.height.saturating_sub(2 + bottom_chrome);
        let body = Rect::new(area.x, area.y + 2, area.width, body_h);
        let line_y = body.bottom();
        widgets::hline(buf, area.x, line_y, area.width);
        let py = line_y + 1 + u16::from(tall);
        player_bar(app, buf, Rect::new(area.x, py, area.width, player_h));
        body_area(app, buf, body);
    }
    status_line(app, buf, Rect::new(area.x, area.bottom() - 1, area.width, 1));
    if app.help {
        help::draw(app, buf, area);
    }
}

// ---------------------------------------------------------------- header

fn header(app: &mut App, buf: &mut Buffer, r: Rect) {
    let y = r.y;
    let mut x = put(buf, r.x + 2, y, "navo", 4, bold(theme::FG)) + 4;
    let n = app.providers.len();
    for i in 0..n {
        let p = &app.providers[i];
        let start = x;
        if i == app.active {
            let brand = p.kind.brand_rgb();
            x = put(buf, x, y, app.icons.dot, 1, fg(Rgb(brand[0], brand[1], brand[2]))) + 1;
            x = put(buf, x, y, p.kind.short(), 20, bold(theme::FG));
        } else {
            x = put(buf, x + 2, y, p.kind.short(), 20, fg(theme::FAINT));
        }
        app.hits.push((Rect::new(start, y, x - start, 1), Hit::Provider(i)));
        x += 3;
    }
    // search hint in the middle
    let s = format!("{} Поиск", app.icons.search);
    let sw = text::width(&s) as u16;
    let sx = r.x + (r.width.saturating_sub(sw)) / 2;
    if sx > x + 2 && app.view != View::Search {
        put(buf, sx, y, &s, sw, fg(theme::FAINT));
        app.hits.push((Rect::new(sx, y, sw, 1), Hit::Search));
    }
    // right: account + help
    let right = r.right().saturating_sub(2);
    let hx = put_right(buf, right, y, "?", fg(theme::MUTED));
    app.hits.push((Rect::new(hx, y, 1, 1), Hit::Help));
    if let Some(p) = app.prov().profile() {
        let name = p.display_name.clone();
        let w = text::width(&name) as u16;
        if hx > sx + sw + w + 6 {
            put_right(buf, hx - 3, y, &name, fg(theme::FAINT));
        }
    }
}

// ---------------------------------------------------------------- body

fn body_area(app: &mut App, buf: &mut Buffer, body: Rect) {
    let logged = app.prov().logged_in();
    let show_side = body.width >= 92 && (logged || matches!(app.view, View::Queue | View::Lyrics));
    let side_w: u16 = if show_side { 24 } else { 0 };
    if show_side {
        sidebar(app, buf, Rect::new(body.x, body.y, side_w, body.height));
    }
    let main = Rect::new(body.x + side_w, body.y, body.width - side_w, body.height);
    let view = app.view.clone();
    match view {
        View::Login => login::draw(app, buf, main),
        View::Wave => views::wave(app, buf, main),
        View::Tracks(_) => views::tracks(app, buf, main),
        View::Playlists => views::playlists(app, buf, main),
        View::Queue => views::queue(app, buf, main),
        View::Lyrics => views::lyrics(app, buf, main),
        View::Search => views::search(app, buf, main),
    }
}

fn side_label(app: &App, item: SideItem) -> (String, Option<&'static str>) {
    match item {
        SideItem::Wave => ("Моя волна".into(), Some("1")),
        SideItem::Liked => ("Любимое".into(), Some("2")),
        SideItem::Playlists => ("Плейлисты".into(), Some("3")),
        SideItem::Playlist(i) => (
            app.prov().playlists.ready().and_then(|v| v.get(i)).map(|p| p.title.clone()).unwrap_or_default(),
            None,
        ),
        SideItem::Queue => ("Очередь".into(), Some("4")),
        SideItem::Lyrics => ("Текст".into(), Some("5")),
    }
}

fn side_active(app: &App, item: SideItem) -> bool {
    use crate::app::ListKey;
    match (item, &app.view) {
        (SideItem::Wave, View::Wave) => true,
        (SideItem::Liked, View::Tracks(ListKey::Liked)) => true,
        (SideItem::Playlists, View::Playlists) => true,
        (SideItem::Playlist(i), View::Tracks(ListKey::Playlist(id))) => {
            app.prov().playlists.ready().and_then(|v| v.get(i)).is_some_and(|p| &p.id == id)
        }
        (SideItem::Queue, View::Queue) => true,
        (SideItem::Lyrics, View::Lyrics) => true,
        _ => false,
    }
}

fn sidebar(app: &mut App, buf: &mut Buffer, r: Rect) {
    let items = app.sidebar_items();
    let x = r.x + 2;
    let w = r.width.saturating_sub(4);
    let mut y = r.y + 1;
    let focus = app.focus == Pane::Sidebar;
    let vis = app.side.visual(app.t);
    let mut ys = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        if matches!(item, SideItem::Queue) {
            y += 1; // air between groups
        }
        if y >= r.bottom() {
            break;
        }
        ys.push(y);
        // eased selection highlight (cross-fades between neighbouring rows)
        if focus {
            let s = 1.0 - (i as f32 - vis).abs();
            if s > 0.02 {
                widgets::tint(buf, Rect::new(x - 1, y, w + 2, 1), app.theme.selection_bg(s));
            }
        }
        let (label, key) = side_label(app, *item);
        let active = side_active(app, *item);
        let nested = matches!(item, SideItem::Playlist(_));
        let style = if focus && i == app.side.sel {
            bold(app.theme.accent)
        } else if active {
            bold(theme::FG)
        } else if nested {
            fg(theme::FAINT)
        } else {
            fg(theme::MUTED)
        };
        let lx = if nested { x + 2 } else { x };
        put(buf, lx, y, &label, w.saturating_sub(lx - x + 2), style);
        if let Some(k) = key {
            put_right(buf, x + w, y, k, fg(theme::LINE.mix(theme::FAINT, 0.55)));
        }
        app.hits.push((Rect::new(r.x, y, r.width, 1), Hit::Side(i)));
        y += 1;
    }
}

// ---------------------------------------------------------------- covers

/// Draw a cover into `area` (Sixel when available, else half blocks).
pub fn cover(app: &mut App, buf: &mut Buffer, area: Rect, url: Option<&str>, radius: f32) {
    if area.width == 0 || area.height == 0 || app.art == ArtKind::Off {
        return;
    }
    let bg = app.theme.bg();
    let Some(url) = url else {
        art::draw_placeholder(buf, area, radius, bg, theme::SKELETON);
        return;
    };
    app.request_cover(url);
    if app.art == ArtKind::Sixel && !app.help {
        if let Some(proto) = app.covers.sixel(url, area.width, area.height) {
            ratatui::widgets::Widget::render(ratatui_image::Image::new(proto), area, buf);
            return;
        }
        app.request_sixel(url, area.width, area.height);
    }
    match app.covers.pixels(url, area.width, area.height * 2) {
        Some(px) => art::draw_halfblocks(buf, area, &px, radius, bg),
        None => art::draw_placeholder(buf, area, radius, bg, theme::SKELETON),
    }
}

// ---------------------------------------------------------------- player bar

fn tech_line(app: &App) -> String {
    match &app.snap.info {
        Some(i) => {
            let mut parts = vec![i.codec.clone()];
            if let Some(b) = i.bitrate_kbps.filter(|_| !i.lossless) {
                parts.push(format!("{b} кбит/с"));
            }
            if let Some(r) = i.sample_rate {
                parts.push(text::khz(r));
            }
            parts.join(" · ")
        }
        None => String::new(),
    }
}

fn player_bar(app: &mut App, buf: &mut Buffer, r: Rect) {
    let x0 = r.x + 2;
    let right = r.right().saturating_sub(2);
    let tall = r.height >= 5;
    let mut tx = x0;
    if tall && app.art != ArtKind::Off {
        let url = app.now.as_ref().and_then(|t| t.cover_url.clone());
        cover(app, buf, Rect::new(x0, r.y, 10, 5), url.as_deref(), 1.2);
        tx = x0 + 13;
    }
    let (title_y, artist_y, prog_y, ctl_y) =
        if tall { (r.y, r.y + 1, r.y + 3, r.y + 4) } else { (r.y, r.y, r.y + 1, r.y + 2) };

    // title / artist
    let tech =
        if app.opening { format!("{} загрузка", widgets::spinner(app.t)) } else { tech_line(app) };
    let tech_w = text::width(&tech) as u16;
    match app.now.clone() {
        Some(t) => {
            let max = right.saturating_sub(tx + tech_w + 4);
            let mut x = put(buf, tx, title_y, &t.full_title(), max, bold(theme::FG));
            if t.liked == Some(true) {
                x = put(buf, x + 2, title_y, app.icons.heart, 2, fg(theme::MUTED));
            }
            let _ = x;
            let mut parts: Vec<(String, ratatui::style::Style)> = vec![(t.artist_line(), fg(theme::MUTED))];
            if let Some(a) = &t.album {
                parts.push(("  ·  ".into(), fg(theme::FAINT)));
                parts.push((a.title.clone(), fg(theme::FAINT)));
            }
            if tall {
                let p: Vec<(&str, ratatui::style::Style)> =
                    parts.iter().map(|(s, st)| (s.as_str(), *st)).collect();
                spans(buf, tx, artist_y, right.saturating_sub(tech_w + 2), &p);
            } else {
                let ax = x + 3;
                if ax < right.saturating_sub(tech_w + 4) {
                    put(
                        buf,
                        ax,
                        artist_y,
                        &t.artist_line(),
                        right.saturating_sub(tech_w + 4) - ax,
                        fg(theme::MUTED),
                    );
                }
            }
        }
        None => {
            put(buf, tx, title_y, "Ничего не играет", 40, fg(theme::MUTED));
            if tall {
                spans(
                    buf,
                    tx,
                    artist_y,
                    right,
                    &[("Выберите трек и нажмите ", fg(theme::FAINT)), ("Enter", fg(theme::MUTED))],
                );
            }
        }
    }
    put_right(buf, right, title_y, &tech, fg(theme::FAINT));

    // progress
    let dur = app.duration();
    let has = app.now.is_some();
    let el = if has { format_duration(app.pos) } else { "—".into() };
    let tot = if has && !dur.is_zero() { format_duration(dur) } else { "—".into() };
    let ew = (text::width(&el) as u16).max(4);
    put_right(buf, tx + ew, prog_y, &el, fg(theme::MUTED));
    let bar_x = tx + ew + 2;
    let tw = (text::width(&tot) as u16).max(4);
    let bar_w = right.saturating_sub(bar_x + tw + 2);
    let frac = if dur.is_zero() { 0.0 } else { app.pos.as_secs_f64() / dur.as_secs_f64() };
    widgets::progress(buf, bar_x, prog_y, bar_w, frac, &app.theme);
    app.hits.push((Rect::new(bar_x, prog_y, bar_w, 1), Hit::Progress));
    put(buf, bar_x + bar_w + 2, prog_y, &tot, tw, fg(theme::FAINT));

    // controls
    let ic = app.icons;
    let playing = app.snap.state == PlayState::Playing;
    let mut x = tx;
    let ctl = |buf: &mut Buffer, x: &mut u16, s: &str, st, hit: Hit, hits: &mut Vec<(Rect, Hit)>| {
        let w = text::width(s) as u16;
        put(buf, *x, ctl_y, s, w, st);
        hits.push((Rect::new(*x, ctl_y, w.max(1), 1), hit));
        *x += w + 3;
    };
    let mut hits = std::mem::take(&mut app.hits);
    ctl(buf, &mut x, ic.prev, fg(theme::MUTED), Hit::Prev, &mut hits);
    ctl(buf, &mut x, if playing { ic.pause } else { ic.play }, bold(theme::FG), Hit::Toggle, &mut hits);
    ctl(buf, &mut x, ic.next, fg(theme::MUTED), Hit::Next, &mut hits);
    x += 2;
    let shuf = app.queue.shuffle();
    ctl(buf, &mut x, ic.shuffle, fg(if shuf { theme::FG } else { theme::FAINT }), Hit::Shuffle, &mut hits);
    let rep = app.queue.repeat();
    let rep_s = if rep == RepeatMode::One { ic.repeat_one } else { ic.repeat };
    ctl(
        buf,
        &mut x,
        rep_s,
        fg(if rep == RepeatMode::Off { theme::FAINT } else { theme::FG }),
        Hit::Repeat,
        &mut hits,
    );
    app.hits = hits;

    // volume ramp
    x += 2;
    const VOL_W: u16 = 10;
    let vol = app.snap.volume.clamp(0.0, 1.0);
    if x + VOL_W + 8 < right {
        let halves = (vol * VOL_W as f32 * 2.0).round() as u16;
        for i in 0..VOL_W {
            let (ch, c) = if i * 2 + 2 <= halves {
                ("━", theme::MUTED)
            } else if i * 2 < halves {
                ("╸", theme::MUTED)
            } else {
                ("━", theme::LINE)
            };
            put(buf, x + i, ctl_y, ch, 1, fg(c));
        }
        app.hits.push((Rect::new(x, ctl_y, VOL_W, 1), Hit::Volume));
        x = put(
            buf,
            x + VOL_W + 2,
            ctl_y,
            &format!("{} %", (vol * 100.0).round() as u32),
            5,
            fg(theme::FAINT),
        );
    }

    // visualizer on the right
    let vx = x + 4;
    if r.width >= 84 && vx + 12 < right {
        let vw = (right - vx).min(48);
        let area = Rect::new(right - vw, ctl_y, vw, 1);
        let bands = app.spectrum.clone();
        let style = app.viz;
        widgets::visualizer(buf, area, &bands, style, &app.theme, true);
    }
}

// ---------------------------------------------------------------- status

fn status_line(app: &mut App, buf: &mut Buffer, r: Rect) {
    let x = r.x + 2;
    let right = r.right().saturating_sub(2);
    if let Some(s) = &app.status {
        if s.error {
            put(buf, x, r.y, app.icons.dot, 1, fg(theme::ERROR));
            put(buf, x + 2, r.y, &s.text, right.saturating_sub(x + 2), fg(theme::FG));
        } else {
            put(buf, x, r.y, &s.text, right - x, fg(theme::MUTED));
        }
        return;
    }
    let hints: &[(&str, &str)] = if app.fullscreen {
        &[("Space", "пауза"), ("← →", "перемотка"), ("v", "визуализатор"), ("Esc", "назад")]
    } else {
        &[("Space", "пауза"), ("n", "дальше"), ("/", "поиск"), ("f", "сейчас играет"), ("?", "клавиши")]
    };
    let mut cx = x;
    for (k, l) in hints {
        let parts = [(*k, fg(theme::MUTED)), (" ", fg(theme::FAINT)), (*l, fg(theme::FAINT))];
        if cx + widgets::spans_width(&parts) > right {
            break;
        }
        cx = spans(buf, cx, r.y, right, &parts) + 3;
    }
    // right: where the queue comes from
    if let Some(origin) = origin_label(app) {
        let w = text::width(&origin) as u16;
        if cx + w + 4 < right {
            put_right(buf, right, r.y, &origin, fg(theme::FAINT));
        }
    }
}

pub fn origin_label(app: &App) -> Option<String> {
    use navo_core::QueueOrigin as O;
    if app.queue.is_empty() {
        return None;
    }
    let pos = app.queue.current_index().map_or(0, |i| i + 1);
    let from = match app.queue.origin() {
        O::Manual => "Очередь".to_string(),
        O::Liked => "Из «Любимого»".to_string(),
        O::Playlist(t) | O::Album(t) | O::Artist(t) => format!("Из «{t}»"),
        O::Search(q) => format!("Поиск «{q}»"),
        O::Wave => return Some("Моя волна".into()),
    };
    Some(format!("{from} · {pos} из {}", app.queue.len()))
}

// ---------------------------------------------------------------- compact

/// Tiny terminals: just the essentials, centred.
fn compact(app: &mut App, buf: &mut Buffer, area: Rect) {
    if area.height < 3 || area.width < 10 {
        return;
    }
    let inner = Rect::new(area.x + 2, area.y, area.width.saturating_sub(4), area.height);
    put(buf, inner.x, area.y, "navo", 4, bold(theme::FG));
    let p = &app.providers[app.active];
    let brand = p.kind.brand_rgb();
    let short = p.kind.short();
    let sw = text::width(short) as u16 + 2;
    let px = inner.right().saturating_sub(sw);
    put(buf, px, area.y, app.icons.dot, 1, fg(Rgb(brand[0], brand[1], brand[2])));
    put(buf, px + 2, area.y, short, sw, fg(theme::MUTED));
    let mid = area.y + area.height / 2;
    let mut y = mid.saturating_sub(2).max(area.y + 2);
    match app.now.clone() {
        Some(t) => {
            widgets::put_center(
                buf,
                inner,
                y,
                &text::truncate(&t.full_title(), inner.width as usize),
                bold(theme::FG),
            );
            y += 1;
            widgets::put_center(
                buf,
                inner,
                y,
                &text::truncate(&t.artist_line(), inner.width as usize),
                fg(theme::MUTED),
            );
        }
        None => widgets::put_center(buf, inner, y, "Ничего не играет", fg(theme::MUTED)),
    }
    y += 2;
    if y < area.bottom() {
        let dur = app.duration();
        let frac = if dur.is_zero() { 0.0 } else { app.pos.as_secs_f64() / dur.as_secs_f64() };
        let el = format_duration(app.pos);
        let ew = text::width(&el) as u16;
        put(buf, inner.x, y, &el, ew, fg(theme::MUTED));
        let tot = if dur.is_zero() { "—".to_string() } else { format_duration(dur) };
        let tw = text::width(&tot) as u16;
        let bw = inner.width.saturating_sub(ew + tw + 2);
        widgets::progress(buf, inner.x + ew + 1, y, bw, frac, &app.theme);
        app.hits.push((Rect::new(inner.x + ew + 1, y, bw, 1), Hit::Progress));
        put_right(buf, inner.right(), y, &tot, fg(theme::FAINT));
    }
    y += 2;
    if y < area.bottom() {
        let ic = app.icons;
        let play = if app.is_playing() { ic.pause } else { ic.play };
        let s = format!("{}   {}   {}", ic.prev, play, ic.next);
        widgets::put_center(buf, inner, y, &s, fg(theme::FG));
    }
    if app.help {
        // no room for the overlay; show a one-line hint instead
        widgets::put_center(
            buf,
            inner,
            area.bottom() - 1,
            "Окно слишком маленькое для справки",
            fg(theme::FAINT),
        );
    }
}

// ---------------------------------------------------------------- list helper

/// Fetch, update (scroll into view) and store back the state of the current list.
pub fn sync_list(app: &mut App, height: usize, len: usize) -> ListState {
    let ls = app.list_state_mut();
    if len > 0 && ls.sel >= len {
        ls.sel = len - 1;
    }
    ls.scroll_into_view(height, len);
    let out = ls.clone();
    app.page = height.max(1);
    out
}

/// Strength of the selection highlight on row `i` (0..=1).
pub fn sel_strength(ls: &ListState, i: usize, t: f64) -> f32 {
    (1.0 - (i as f32 - ls.visual(t)).abs()).max(0.0)
}
