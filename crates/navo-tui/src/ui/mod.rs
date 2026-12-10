//! Rendering. `draw` is a pure function of [`App`] state (plus the clock in
//! `app.t`), so snapshots are deterministic.
//!
//! Layout (wide terminal):
//!
//! ```text
//! ▌navo   ▄ Яндекс   ▄ Spotify           ⌕ поиск            Алекс · Плюс  [?]
//! ┌─────────────────────────┬──┤ любимое · 27 треков ├───────────────────────┐
//! │ sidebar                 │ main pane                                      │
//! └─────────────────────────┴───────────────────────────────────────────────┘
//!   cover  title / artist / progress / transport (2 rows of sprites)
//!   [space] пауза  [n] дальше …                            из «любимого» · 03/27
//! ```

pub mod bigfont;
mod boot;
mod help;
mod login;
mod nowplaying;
pub mod qr;
mod views;
pub mod widgets;

use crate::app::{App, ArtKind, Hit, ListState, Pane, SideItem, View};
use crate::art;
use crate::glyphs::{self, Glyph, Size};
use crate::text;
use crate::theme::Rgb;
use navo_core::{PlayState, RepeatMode, format_duration};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use widgets::{bold, cell, fg, put, put_right, spans};

/// Sidebar width including the separator column.
const SIDE_W: u16 = 25;

/// Draw the whole UI into `buf`.
pub fn draw(app: &mut App, buf: &mut Buffer) {
    app.hits.clear();
    let area = buf.area;
    widgets::paint_bg(buf, area, app.theme.bg());
    if let Some(p) = app.boot_progress() {
        boot::draw(app, buf, area, p);
        return;
    }
    if area.width < 60 || area.height < 18 {
        compact(app, buf, area);
        return;
    }
    if app.fullscreen {
        nowplaying::draw(app, buf, area);
    } else {
        let (player_h, air_top, air_bottom) = if area.height >= 32 {
            (6u16, 1u16, 1u16)
        } else if area.height >= 24 {
            (5, 1, 0)
        } else {
            (3, 0, 0)
        };
        header(app, buf, Rect::new(area.x, area.y, area.width, 1));
        let bottom_chrome = 1 + air_top + player_h + air_bottom + 1;
        let body_h = area.height.saturating_sub(2 + bottom_chrome);
        let body = Rect::new(area.x, area.y + 2, area.width, body_h);
        let py = body.bottom() + 1 + air_top;
        frame(app, buf, body);
        body_area(app, buf, body);
        player_bar(app, buf, Rect::new(area.x, py, area.width, player_h));
    }
    status_line(app, buf, Rect::new(area.x, area.bottom() - 1, area.width, 1));
    if app.help {
        help::draw(app, buf, area);
    }
}

// ---------------------------------------------------------------- header

fn header(app: &mut App, buf: &mut Buffer, r: Rect) {
    let p = app.theme.pal;
    let y = r.y;
    let neon = p.is_neon();
    // logo
    let mut x = r.x + 1;
    if neon {
        cell(buf, x, y, '▌', p.primary);
    }
    x += 1;
    let logo_st = bold(if neon { p.primary } else { p.text });
    match app.glitch_phase() {
        Some(ph) => widgets::glitch_text(buf, x, y, "navo", logo_st, ph, &app.theme),
        None => {
            put(buf, x, y, "navo", 4, logo_st);
        }
    }
    x += 4 + 4;
    // provider tabs
    let n = app.providers.len();
    let text_icons = app.text_icons();
    for i in 0..n {
        let kind = app.providers[i].kind;
        let active = i == app.active;
        let start = x;
        if text_icons {
            let b = kind.brand_rgb();
            x = put(buf, x, y, app.icons.dot, 1, fg(Rgb(b[0], b[1], b[2]))) + 1;
        } else {
            let sp = glyphs::brand(kind, Size::Small);
            x = widgets::sprite(buf, x, y, sp, p.text) + 1;
        }
        let st = if active { bold(p.text) } else { fg(p.faint) };
        x = put(buf, x, y, kind.short(), 20, st);
        app.hits.push((Rect::new(start, y, x - start, 1), Hit::Provider(i)));
        app.tabs_end = x;
        if active {
            // tab indicator in the hairline below
            let c = if neon { p.primary } else { app.theme.accent };
            for tx in start..x {
                cell(buf, tx, y + 1, '━', c);
            }
        }
        x += 3;
    }
    // search hint in the middle
    let s = format!("{} поиск", if text_icons { app.icons.search } else { "⌕" });
    let sw = text::width(&s) as u16;
    let sx = r.x + (r.width.saturating_sub(sw)) / 2;
    if sx > x + 2 && app.view != View::Search {
        put(buf, sx, y, &s, sw, fg(p.faint));
        app.hits.push((Rect::new(sx, y, sw, 1), Hit::Search));
    }
    // right: account + help keycap
    let right = r.right().saturating_sub(1);
    let hx = widgets::put_right(buf, right, y, "[?]", fg(p.faint));
    if let Some(c) = buf.cell_mut((hx + 1, y)) {
        c.set_fg(p.muted.color());
    }
    app.hits.push((Rect::new(hx, y, 3, 1), Hit::Help));
    if let Some(pr) = app.prov().profile() {
        let mut name = pr.display_name.clone();
        if let Some(sub) = pr.subscription.as_deref().filter(|s| !s.is_empty()) {
            name = format!("{name} · {sub}");
        }
        let w = text::width(&text::clean(&name)) as u16;
        if hx > sx + sw + w + 6 {
            put_right(buf, hx - 2, y, &name, fg(p.faint));
        }
    }
}

// ---------------------------------------------------------------- frame

/// HUD frame around the body: hairlines with corner brackets, a `┬`/`┴`
/// joint for the sidebar separator and the view title set into the top line.
fn frame(app: &mut App, buf: &mut Buffer, body: Rect) {
    let p = app.theme.pal;
    let line = p.line;
    let corner = if p.is_neon() { p.line.mix(p.primary, 0.55) } else { p.line.mix(p.faint, 0.5) };
    let top = body.y - 1;
    let bot = body.bottom();
    let (l, r) = (body.x, body.right() - 1);
    // top hairline keeps the tab indicator drawn by the header
    for x in l..=r {
        if let Some(c) = buf.cell_mut((x, top))
            && c.symbol() != "━"
        {
            c.set_char('─').set_fg(line.color());
        }
    }
    widgets::hline(buf, l, bot, body.width, line);
    cell(buf, l, top, '┌', corner);
    cell(buf, r, top, '┐', corner);
    cell(buf, l, bot, '└', corner);
    cell(buf, r, bot, '┘', corner);
    if body.height > 1 {
        cell(buf, l, body.y, '│', corner);
        cell(buf, r, body.y, '│', corner);
        cell(buf, l, bot - 1, '│', corner);
        cell(buf, r, bot - 1, '│', corner);
    }
    if show_sidebar(app, body) {
        let sx = body.x + SIDE_W - 1;
        widgets::vline(buf, sx, body.y, body.height, line);
        cell(buf, sx, top, '┬', line);
        cell(buf, sx, bot, '┴', line);
    }
}

fn show_sidebar(app: &App, body: Rect) -> bool {
    let logged = app.prov().logged_in();
    body.width >= 92 && (logged || matches!(app.view, View::Queue | View::Lyrics))
}

/// Set the title of the main pane into the top hairline. Returns nothing;
/// called by the views with their title and subtitle.
pub fn view_title(app: &mut App, buf: &mut Buffer, main: Rect, title: &str, sub: &str) {
    let p = app.theme.pal;
    let y = main.y.saturating_sub(1);
    // without a sidebar the label must clear the tab indicator in the same line
    let label_x = if main.x == buf.area.x { (main.x + 3).max(app.tabs_end + 3) } else { main.x + 3 };
    let max_right = main.right().saturating_sub(2);
    let title_l = title.to_lowercase();
    let mut parts: Vec<(&str, Style)> = vec![(&title_l, bold(p.text))];
    let sep;
    if !sub.is_empty() {
        sep = format!(" · {sub}");
        parts.push((&sep, fg(p.faint)));
    }
    let w = widgets::spans_width(&parts);
    let avail = max_right.saturating_sub(label_x + 4);
    if w > avail {
        // not enough room: shorten the title, drop the subtitle
        let t = text::truncate(&title_l, avail as usize);
        let parts = [(t.as_ref(), bold(p.text))];
        widgets::framed_label(buf, y, label_x, max_right, &parts, p.line);
        return;
    }
    widgets::framed_label(buf, y, label_x, max_right, &parts, p.line);
}

// ---------------------------------------------------------------- body

fn body_area(app: &mut App, buf: &mut Buffer, body: Rect) {
    let show_side = show_sidebar(app, body);
    let side_w: u16 = if show_side { SIDE_W } else { 0 };
    if show_side {
        sidebar(app, buf, Rect::new(body.x, body.y, side_w - 1, body.height));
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
        SideItem::Wave => ("моя волна".into(), Some("1")),
        SideItem::Liked => ("любимое".into(), Some("2")),
        SideItem::Playlists => ("плейлисты".into(), Some("3")),
        SideItem::Playlist(i) => (
            app.prov().playlists.ready().and_then(|v| v.get(i)).map(|p| p.title.clone()).unwrap_or_default(),
            None,
        ),
        SideItem::Queue => ("очередь".into(), Some("4")),
        SideItem::Lyrics => ("текст".into(), Some("5")),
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
    let p = app.theme.pal;
    let items = app.sidebar_items();
    let x = r.x + 2;
    let w = r.width.saturating_sub(4);
    let mut y = r.y + 1;
    let focus = app.focus == Pane::Sidebar;
    let vis = app.side.visual(app.t);
    widgets::section(buf, x, y, w, "библиотека", &app.theme);
    y += 1;
    for (i, item) in items.iter().enumerate() {
        if matches!(item, SideItem::Queue) {
            y += 1;
            if y + 1 >= r.bottom() {
                break;
            }
            widgets::section(buf, x, y, w, "плеер", &app.theme);
            y += 1;
        }
        if y >= r.bottom() {
            break;
        }
        // eased selection highlight (cross-fades between neighbouring rows)
        if focus {
            let s = 1.0 - (i as f32 - vis).abs();
            widgets::selection(buf, Rect::new(x - 1, y, w + 2, 1), s, true, &app.theme);
        }
        let (label, key) = side_label(app, *item);
        let active = side_active(app, *item);
        let nested = matches!(item, SideItem::Playlist(_));
        let style = if focus && i == app.side.sel {
            bold(app.theme.accent)
        } else if active {
            bold(p.text)
        } else if nested {
            fg(p.faint)
        } else {
            fg(p.muted)
        };
        if active && !(focus && (i as f32 - vis).abs() < 0.5) {
            cell(buf, x - 1, y, '▌', if p.is_neon() { p.primary } else { app.theme.accent });
        }
        let lx = if nested { x + 2 } else { x };
        put(buf, lx, y, &label, w.saturating_sub(lx - x + 2), style);
        if let Some(k) = key {
            put_right(buf, x + w, y, k, fg(p.line.mix(p.faint, 0.7)));
        }
        app.hits.push((Rect::new(r.x, y, r.width, 1), Hit::Side(i)));
        y += 1;
    }
}

// ---------------------------------------------------------------- covers

/// Render an encoded Sixel protocol into `area`.
///
/// ratatui-image marks the top-left cell with the whole escape sequence as its
/// symbol (`ForcedWidth(1)`) and every other cell of the image `Skip`. Both
/// differ from any ordinary cell in `Buffer::diff`, so whenever an image cell
/// turns into text or background the terminal gets a write for it (Windows
/// Terminal erases the image pixels under a written cell), and when a
/// *different* image lands on the same cells the changed anchor re-sends it.
/// The anchor's style is pinned to the plain background so a moving selection
/// ramp under a row never re-sends an unchanged thumbnail.
fn sixel_image(
    buf: &mut Buffer,
    area: Rect,
    proto: &ratatui_image::protocol::Protocol,
    bg: ratatui::style::Color,
) {
    ratatui::widgets::Widget::render(ratatui_image::Image::new(proto), area, buf);
    if let Some(c) = buf.cell_mut((area.x, area.y)) {
        c.set_fg(ratatui::style::Color::Reset).set_bg(bg);
        c.modifier = ratatui::style::Modifier::empty();
    }
}

/// Draw a cover into `area` (Sixel when available, else half blocks).
pub fn cover(app: &mut App, buf: &mut Buffer, area: Rect, url: Option<&str>, radius: f32) {
    if area.width == 0 || area.height == 0 || app.art == ArtKind::Off {
        return;
    }
    let bg = app.theme.bg();
    let skel = app.theme.pal.skeleton;
    let Some(url) = url else {
        art::draw_placeholder(buf, area, radius, bg, skel);
        return;
    };
    app.request_cover(url);
    if app.art == ArtKind::Sixel && !app.help {
        // request first: in snapshot mode the encode is synchronous
        app.request_sixel(url, area.width, area.height);
        if let Some(proto) = app.covers.sixel(url, area.width, area.height) {
            sixel_image(buf, area, proto, bg);
            return;
        }
    }
    match app.covers.pixels(url, area.width, area.height * 2) {
        Some(px) => art::draw_halfblocks(buf, area, &px, radius, bg),
        None => art::draw_placeholder(buf, area, radius, bg, skel),
    }
}

/// Small list thumbnail (4×2 cells): the real cover as Sixel when the picker
/// is active, half blocks otherwise and while the Sixel is still encoding.
/// Only called for visible rows; encoding is cached per (url, w, h).
///
/// With the help overlay open the thumbnails fall back to half blocks, like
/// the big covers: the overlay's cells get written (erasing image pixels under
/// them) and closing it goes through `force_redraw`, which re-sends every
/// image.
pub fn thumb(app: &mut App, buf: &mut Buffer, area: Rect, url: Option<&str>) {
    if area.width == 0 || area.height == 0 || app.art == ArtKind::Off {
        return;
    }
    let bg = app.theme.bg();
    let skel = app.theme.pal.skeleton;
    let Some(url) = url else {
        art::draw_placeholder(buf, area, 0.0, bg, skel);
        return;
    };
    app.request_cover(url);
    if app.art == ArtKind::Sixel && !app.help {
        // request first: in snapshot mode the encode is synchronous
        app.request_sixel(url, area.width, area.height);
        if let Some(proto) = app.covers.sixel(url, area.width, area.height) {
            sixel_image(buf, area, proto, bg);
            return;
        }
    }
    match app.covers.pixels(url, area.width, area.height * 2) {
        Some(px) => art::draw_halfblocks(buf, area, &px, 0.0, bg),
        None => art::draw_placeholder(buf, area, 0.0, bg, skel),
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

/// Transport sprite: `Large` for the two-row control block, `Small` inline.
fn transport_glyph(app: &App, g: Glyph) -> &'static glyphs::Sprite {
    let _ = app;
    glyphs::glyph(g, Size::Large)
}

/// One control in the two-row block: sprite on `y`, key hint under it.
#[allow(clippy::too_many_arguments)]
fn control(
    app: &mut App,
    buf: &mut Buffer,
    x: u16,
    y: u16,
    g: Glyph,
    ink: Rgb,
    key: &str,
    hit: Hit,
    hints: bool,
) -> u16 {
    let p = app.theme.pal;
    let sp = transport_glyph(app, g);
    let w = sp.w().max(1);
    widgets::sprite(buf, x, y, sp, ink);
    if hints {
        let kw = text::width(key) as u16;
        let kx = x + w.saturating_sub(kw) / 2;
        put(buf, kx, y + sp.h(), key, kw, fg(p.faint));
    }
    app.hits.push((Rect::new(x, y, w, sp.h().max(1)), hit));
    x + w
}

fn player_bar(app: &mut App, buf: &mut Buffer, r: Rect) {
    let p = app.theme.pal;
    let x0 = r.x + 2;
    let right = r.right().saturating_sub(2);
    let tall = r.height >= 5;
    let mut tx = x0;
    if tall && app.art != ArtKind::Off {
        let ch = r.height;
        let cw = ch * 2;
        let url = app.now.as_ref().and_then(|t| t.cover_url.clone());
        cover(app, buf, Rect::new(x0, r.y, cw, ch), url.as_deref(), 1.2);
        tx = x0 + cw + 3;
    }
    let (title_y, artist_y, prog_y, ctl_y) = match r.height {
        6 => (r.y, r.y + 1, r.y + 3, r.y + 4),
        5 => (r.y, r.y + 1, r.y + 2, r.y + 3),
        _ => (r.y, r.y, r.y + 1, r.y + 2),
    };

    // title / artist
    let tech =
        if app.opening { format!("{} загрузка", widgets::spinner(app.t)) } else { tech_line(app) };
    let tech_w = text::width(&tech) as u16;
    match app.now.clone() {
        Some(t) => {
            let max = right.saturating_sub(tx + tech_w + 4);
            let title = {
                let full = t.full_title();
                let pr = app.decrypt_progress();
                if pr < 1.0 { text::decrypt(&full, pr, (app.t * 30.0) as u32) } else { full }
            };
            let mut x = put(buf, tx, title_y, &title, max, bold(p.text));
            if t.liked == Some(true) {
                x = put(
                    buf,
                    x + 2,
                    title_y,
                    if app.text_icons() { app.icons.heart } else { "♥" },
                    2,
                    fg(p.muted),
                );
            }
            let _ = x;
            let mut parts: Vec<(String, Style)> = vec![(t.artist_line(), fg(p.muted))];
            if let Some(a) = &t.album {
                parts.push(("  ·  ".into(), fg(p.faint)));
                parts.push((a.title.clone(), fg(p.faint)));
            }
            if tall {
                let ps: Vec<(&str, Style)> = parts.iter().map(|(s, st)| (s.as_str(), *st)).collect();
                spans(buf, tx, artist_y, right.saturating_sub(tech_w + 2), &ps);
            } else {
                let ax = x + 3;
                if ax < right.saturating_sub(tech_w + 4) {
                    put(
                        buf,
                        ax,
                        artist_y,
                        &t.artist_line(),
                        right.saturating_sub(tech_w + 4) - ax,
                        fg(p.muted),
                    );
                }
            }
        }
        None => {
            put(buf, tx, title_y, "ничего не играет", 40, fg(p.muted));
            if tall {
                let _ =
                    widgets::keycap(buf, tx, artist_y, right, "enter", "сыграть выбранный трек", &app.theme);
            }
        }
    }
    put_right(buf, right, title_y, &tech, fg(p.faint));

    // progress
    let dur = app.duration();
    let has = app.now.is_some();
    let el = if has { format_duration(app.pos) } else { "—".into() };
    let tot = if has && !dur.is_zero() { format_duration(dur) } else { "—".into() };
    let ew = (text::width(&el) as u16).max(4);
    put_right(buf, tx + ew, prog_y, &el, fg(p.muted));
    let bar_x = tx + ew + 2;
    let tw = (text::width(&tot) as u16).max(4);
    let bar_w = right.saturating_sub(bar_x + tw + 2);
    let frac = if dur.is_zero() { 0.0 } else { app.pos.as_secs_f64() / dur.as_secs_f64() };
    let level = if app.is_playing() { app.level } else { 0.0 };
    widgets::progress(buf, bar_x, prog_y, bar_w, frac, app.snap.buffered, level, &app.theme);
    app.hits.push((Rect::new(bar_x, prog_y, bar_w, 1), Hit::Progress));
    put(buf, bar_x + bar_w + 2, prog_y, &tot, tw, fg(p.faint));

    // controls
    let playing = app.snap.state == PlayState::Playing;
    let shuf = app.queue.shuffle();
    let rep = app.queue.repeat();
    let main_ink = if p.is_neon() { p.primary } else { p.text };
    let mut x = tx;
    if app.text_icons() || !tall {
        // one-row text controls
        let ic = app.icons;
        let ctl =
            |buf: &mut Buffer, x: &mut u16, s: &str, st: Style, hit: Hit, hits: &mut Vec<(Rect, Hit)>| {
                let w = text::width(s) as u16;
                put(buf, *x, ctl_y, s, w, st);
                hits.push((Rect::new(*x, ctl_y, w.max(1), 1), hit));
                *x += w + 3;
            };
        let mut hits = std::mem::take(&mut app.hits);
        let (prev, play, pause, next, sh, rp, rp1) = if app.text_icons() {
            (ic.prev, ic.play, ic.pause, ic.next, ic.shuffle, ic.repeat, ic.repeat_one)
        } else {
            ("◀◀", "▶", "■", "▶▶", "⇄", "↻", "↻¹")
        };
        ctl(buf, &mut x, prev, fg(p.muted), Hit::Prev, &mut hits);
        ctl(buf, &mut x, if playing { pause } else { play }, bold(main_ink), Hit::Toggle, &mut hits);
        ctl(buf, &mut x, next, fg(p.muted), Hit::Next, &mut hits);
        x += 2;
        ctl(buf, &mut x, sh, fg(if shuf { p.text } else { p.faint }), Hit::Shuffle, &mut hits);
        let rep_s = if rep == RepeatMode::One { rp1 } else { rp };
        ctl(
            buf,
            &mut x,
            rep_s,
            fg(if rep == RepeatMode::Off { p.faint } else { p.text }),
            Hit::Repeat,
            &mut hits,
        );
        app.hits = hits;
    } else {
        // the key hints need a third row under the sprites
        let hints = r.height >= 6;
        x = control(app, buf, x, ctl_y, Glyph::Prev, p.muted, "p", Hit::Prev, hints) + 2;
        let g = if playing { Glyph::Pause } else { Glyph::Play };
        x = control(app, buf, x, ctl_y, g, main_ink, "space", Hit::Toggle, hints) + 2;
        x = control(app, buf, x, ctl_y, Glyph::Next, p.muted, "n", Hit::Next, hints) + 4;
        let sh_ink = if shuf { p.ok } else { p.faint };
        x = control(app, buf, x, ctl_y, Glyph::Shuffle, sh_ink, "s", Hit::Shuffle, hints) + 2;
        let rg = if rep == RepeatMode::One { Glyph::RepeatOne } else { Glyph::Repeat };
        let rp_ink = if rep == RepeatMode::Off { p.faint } else { p.ok };
        x = control(app, buf, x, ctl_y, rg, rp_ink, "r", Hit::Repeat, hints) + 3;
    }

    // volume ramp
    x += 2;
    const VOL_W: u16 = 10;
    let vol = app.snap.volume.clamp(0.0, 1.0);
    if x + VOL_W + 8 < right {
        widgets::volume(buf, x, ctl_y, VOL_W, vol, &app.theme);
        app.hits.push((Rect::new(x, ctl_y, VOL_W, 1), Hit::Volume));
        let pct = format!("{:>3} %", (vol * 100.0).round() as u32);
        x = put(buf, x + VOL_W + 2, ctl_y, &pct, 5, fg(p.faint));
        if r.height >= 6 && !app.text_icons() {
            put(buf, x - VOL_W - 7, ctl_y + 1, "громкость", 10, fg(p.line.mix(p.faint, 0.8)));
        }
    }

    // visualizer on the right
    let vx = x + 4;
    if r.width >= 84 && vx + 12 < right {
        let vw = (right - vx).min(48);
        let vh = if tall && !app.text_icons() { 2 } else { 1 };
        let area = Rect::new(right - vw, ctl_y, vw, vh);
        let bands = app.spectrum.clone();
        let peaks = app.peaks.clone();
        let style = app.viz;
        widgets::visualizer(buf, area, &bands, &peaks, style, &app.theme, true);
    }
}

// ---------------------------------------------------------------- status

fn status_line(app: &mut App, buf: &mut Buffer, r: Rect) {
    let p = app.theme.pal;
    let x = r.x + 2;
    let right = r.right().saturating_sub(2);
    if let Some(s) = &app.status {
        let c = if s.error { p.error } else { p.ok };
        cell(buf, x - 1, r.y, '▌', c);
        put(
            buf,
            x + 1,
            r.y,
            &s.text,
            right.saturating_sub(x + 1),
            fg(if s.error { p.text } else { p.muted }),
        );
        return;
    }
    let hints: &[(&str, &str)] = if app.fullscreen {
        &[("space", "пауза"), ("← →", "перемотка"), ("v", "визуализатор"), ("esc", "назад")]
    } else {
        &[("space", "пауза"), ("n", "дальше"), ("/", "поиск"), ("f", "сейчас играет"), ("?", "клавиши")]
    };
    let mut cx = x;
    for (k, l) in hints {
        if cx + widgets::keycap_width(k, l) > right {
            break;
        }
        cx = widgets::keycap(buf, cx, r.y, right, k, l, &app.theme) + 3;
    }
    // right: where the queue comes from
    if let Some(origin) = origin_label(app) {
        let w = text::width(&origin) as u16;
        if cx + w + 4 < right {
            put_right(buf, right, r.y, &origin, fg(p.faint));
        }
    }
}

pub fn origin_label(app: &App) -> Option<String> {
    use navo_core::QueueOrigin as O;
    if app.queue.is_empty() {
        return None;
    }
    let len = app.queue.len();
    let pos = app.queue.current_index().map_or(0, |i| i + 1);
    let from = match app.queue.origin() {
        O::Manual => "очередь".to_string(),
        O::Liked => "из «любимого»".to_string(),
        O::Playlist(t) | O::Album(t) | O::Artist(t) => format!("из «{t}»"),
        O::Search(q) => format!("поиск «{q}»"),
        O::Wave => return Some("моя волна".into()),
    };
    Some(format!(
        "{from} · {}/{}",
        text::index(pos.saturating_sub(1), len),
        text::index(len.saturating_sub(1), len)
    ))
}

// ---------------------------------------------------------------- compact

/// Tiny terminals: just the essentials, centred.
fn compact(app: &mut App, buf: &mut Buffer, area: Rect) {
    let p = app.theme.pal;
    if area.height < 3 || area.width < 10 {
        return;
    }
    let inner = Rect::new(area.x + 2, area.y, area.width.saturating_sub(4), area.height);
    put(buf, inner.x, area.y, "navo", 4, bold(if p.is_neon() { p.primary } else { p.text }));
    let pr = &app.providers[app.active];
    let brand = pr.kind.brand_rgb();
    let short = pr.kind.short();
    let sw = text::width(short) as u16 + 2;
    let px = inner.right().saturating_sub(sw);
    put(buf, px, area.y, "●", 1, fg(Rgb(brand[0], brand[1], brand[2])));
    put(buf, px + 2, area.y, short, sw, fg(p.muted));
    let mid = area.y + area.height / 2;
    let mut y = mid.saturating_sub(2).max(area.y + 2);
    match app.now.clone() {
        Some(t) => {
            widgets::put_center(
                buf,
                inner,
                y,
                &text::truncate(&t.full_title(), inner.width as usize),
                bold(p.text),
            );
            y += 1;
            widgets::put_center(
                buf,
                inner,
                y,
                &text::truncate(&t.artist_line(), inner.width as usize),
                fg(p.muted),
            );
        }
        None => widgets::put_center(buf, inner, y, "ничего не играет", fg(p.muted)),
    }
    y += 2;
    if y < area.bottom() {
        let dur = app.duration();
        let frac = if dur.is_zero() { 0.0 } else { app.pos.as_secs_f64() / dur.as_secs_f64() };
        let el = format_duration(app.pos);
        let ew = text::width(&el) as u16;
        put(buf, inner.x, y, &el, ew, fg(p.muted));
        let tot = if dur.is_zero() { "—".to_string() } else { format_duration(dur) };
        let tw = text::width(&tot) as u16;
        let bw = inner.width.saturating_sub(ew + tw + 2);
        let level = if app.is_playing() { app.level } else { 0.0 };
        widgets::progress(buf, inner.x + ew + 1, y, bw, frac, app.snap.buffered, level, &app.theme);
        app.hits.push((Rect::new(inner.x + ew + 1, y, bw, 1), Hit::Progress));
        put_right(buf, inner.right(), y, &tot, fg(p.faint));
    }
    y += 2;
    if y < area.bottom() {
        let play = if app.is_playing() { "■" } else { "▶" };
        let s = format!("◀◀   {play}   ▶▶");
        widgets::put_center(buf, inner, y, &s, fg(p.text));
    }
    if app.help {
        // no room for the overlay; show a one-line hint instead
        widgets::put_center(buf, inner, area.bottom() - 1, "окно слишком маленькое для справки", fg(p.faint));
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
