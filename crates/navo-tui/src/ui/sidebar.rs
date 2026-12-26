//! The left navigation panel: a HUD column with pixel icons, keycaps, a
//! playlist tree, live status and a small system block.
//!
//! ```text
//!  // библиотека ───────
//!  ▌≈  моя волна     ● 1     ← active (neon edge + ramp while focused)
//!   ♥  любимое         2
//!   ♪  плейлисты       3
//!   ├─ Утро без спешки 12
//!   └─ Ночная дорога  ▂▅▃   ← the one that is playing
//!
//!  // плеер ────────────
//!   ≡  очередь      10 4
//!   ¶  текст      sync 5
//!   ◈  настройки       o
//!
//!  // система ──────────
//!   ▄▀ Алекс · Плюс
//!   ◆  flac · 44,1 кГц
//!   ◀) Realtek(R) Audio
//! ```
//!
//! Rows are laid out as a scrollable list (headers and gaps included) so a
//! long playlist tree scrolls with a thin scrollbar on the panel edge. Two
//! widths: 25 columns from 92 terminal columns up (status column, counts,
//! system block) and 21 columns below that (icons, labels and keycaps only).

use super::widgets::{self, bold, cell, fg, put};
use crate::app::{App, Hit, ListKey, Load, Pane, SideItem, View};
use crate::glyphs::{self, Glyph, Size};
use crate::text;
use crate::theme::{Rgb, Theme};
use navo_core::QueueOrigin;
use navo_core::tr;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

/// Panel width including the separator column, wide layout.
pub const WIDE: u16 = 25;
/// Panel width including the separator column, narrow layout (80–91 columns).
pub const NARROW: u16 = 21;
/// Seconds the scanline sweep takes after the panel gets focus.
pub const SWEEP_SECS: f64 = 0.55;

/// Width (with separator) of the panel for a body of this size.
pub fn width(body: Rect) -> u16 {
    if body.width >= 92 { WIDE } else { NARROW }
}

/// Is the panel drawn at all? Below 80 columns the list takes the whole body.
pub fn shown(app: &App, body: Rect) -> bool {
    let logged = app.prov().logged_in();
    body.width >= 80 && (logged || matches!(app.view, View::Queue | View::Lyrics | View::Settings))
}

/// One line of the scrollable column.
#[derive(Debug, Clone, Copy)]
enum Row {
    Header(&'static str),
    Item(usize),
    Gap,
}

/// Fixed columns of the panel.
struct Cols {
    x0: u16,
    w: u16,
    /// `▌` edge of the active / selected row.
    edge: u16,
    /// Icon (two cells) or tree guide.
    icon: u16,
    label: u16,
    /// Exclusive right edge of the status column (wide layout only).
    status_end: Option<u16>,
    /// Keycap digit.
    key: u16,
    /// Scrollbar column, the last one before the separator.
    bar: u16,
}

fn cols(r: Rect) -> Cols {
    let wide = r.width >= WIDE - 1;
    let bar = r.right().saturating_sub(1);
    let key = bar.saturating_sub(2);
    Cols {
        x0: r.x,
        w: r.width,
        edge: r.x + 1,
        icon: r.x + 3,
        label: r.x + 6,
        status_end: wide.then(|| key.saturating_sub(1)),
        key,
        bar,
    }
}

fn label(app: &App, item: SideItem) -> (String, Option<&'static str>, Option<Glyph>) {
    match item {
        SideItem::Wave => (tr!("моя волна", "my wave", "tölqinim").into(), Some("1"), Some(Glyph::Wave)),
        SideItem::Liked => (tr!("любимое", "liked", "sevimlilar").into(), Some("2"), Some(Glyph::Heart)),
        SideItem::Playlists => {
            (tr!("плейлисты", "playlists", "pleylistlar").into(), Some("3"), Some(Glyph::Playlist))
        }
        SideItem::Playlist(i) => (
            app.prov().playlists.ready().and_then(|v| v.get(i)).map(|p| p.title.clone()).unwrap_or_default(),
            None,
            None,
        ),
        SideItem::Queue => (tr!("очередь", "queue", "navbat").into(), Some("4"), Some(Glyph::Queue)),
        SideItem::Lyrics => (tr!("текст", "lyrics", "matn").into(), Some("5"), Some(Glyph::Lyrics)),
        SideItem::Settings => {
            (tr!("настройки", "settings", "sozlamalar").into(), Some("o"), Some(Glyph::Settings))
        }
    }
}

/// Does `item` correspond to the view in the main pane?
fn active(app: &App, item: SideItem) -> bool {
    match (item, &app.view) {
        (SideItem::Wave, View::Wave) => true,
        (SideItem::Liked, View::Tracks(ListKey::Liked)) => true,
        (SideItem::Playlists, View::Playlists) => true,
        (SideItem::Playlist(i), View::Tracks(ListKey::Playlist(id))) => {
            app.prov().playlists.ready().and_then(|v| v.get(i)).is_some_and(|p| &p.id == id)
        }
        (SideItem::Queue, View::Queue) => true,
        (SideItem::Lyrics, View::Lyrics) => true,
        (SideItem::Settings, View::Settings) => true,
        _ => false,
    }
}

/// Live status shown right of a label (real data only).
enum Status {
    None,
    /// Acid dot with a brightness 0..=1.
    Dot(f32),
    Count(String),
    Sync,
    /// Playing from this playlist: live mini equaliser / paused mark.
    Eq,
    Paused,
}

impl Status {
    fn width(&self) -> u16 {
        match self {
            Status::None => 0,
            Status::Dot(_) | Status::Paused => 1,
            Status::Count(s) => text::width(s) as u16,
            Status::Sync => 4,
            Status::Eq => 3,
        }
    }
}

/// Is the wave queue the one of the active provider?
fn wave_active(app: &App) -> bool {
    app.queue.is_wave() && app.queue.tracks().first().is_some_and(|t| t.provider == app.prov().kind)
}

fn status(app: &App, item: SideItem) -> Status {
    match item {
        SideItem::Wave if wave_active(app) => {
            if app.is_playing() {
                // slow pulse in neon with motion, steady otherwise
                let k = if app.theme.fx() {
                    0.55 + 0.45 * (0.5 + 0.5 * (app.t * std::f64::consts::TAU * 0.7).sin()) as f32
                } else {
                    1.0
                };
                Status::Dot(k)
            } else {
                Status::Dot(0.4)
            }
        }
        SideItem::Queue if !app.queue.is_empty() => Status::Count(text::thousands(app.queue.len() as u64)),
        SideItem::Lyrics => match app.current_lyrics() {
            Some(Load::Ready(Some(l))) if l.synced => Status::Sync,
            _ => Status::None,
        },
        SideItem::Playlist(i) => {
            let Some(pl) = app.prov().playlists.ready().and_then(|v| v.get(i)) else { return Status::None };
            let playing_from = app.now.is_some()
                && app.queue.tracks().first().is_some_and(|t| t.provider == pl.provider)
                && matches!(app.queue.origin(), QueueOrigin::Playlist(t) if *t == pl.title);
            if playing_from {
                if app.is_playing() { Status::Eq } else { Status::Paused }
            } else {
                match pl.track_count {
                    Some(n) => Status::Count(text::thousands(n as u64)),
                    None => Status::None,
                }
            }
        }
        _ => Status::None,
    }
}

/// `// label ─────` : HUD section header with a hairline to the panel edge.
fn header(buf: &mut Buffer, c: &Cols, y: u16, label: &str, th: &Theme) {
    let p = &th.pal;
    let x = c.edge + 1;
    let x1 = put(buf, x, y, "//", 2, fg(p.faint));
    let x2 = put(buf, x1 + 1, y, label, c.bar.saturating_sub(x1 + 2), fg(p.muted));
    if x2 + 1 < c.bar {
        widgets::hline(buf, x2 + 1, y, c.bar - (x2 + 1), p.line.mix(p.faint, 0.3));
    }
}

#[allow(clippy::too_many_arguments)]
fn item(
    app: &App,
    buf: &mut Buffer,
    c: &Cols,
    y: u16,
    items: &[SideItem],
    i: usize,
    focus: bool,
    vis: f32,
    hits: &mut Vec<(Rect, Hit)>,
) {
    let th = &app.theme;
    let p = th.pal;
    let it = items[i];
    let (name, key, glyph) = label(app, it);
    let is_active = active(app, it);
    let nested = matches!(it, SideItem::Playlist(_));
    let s = (1.0 - (i as f32 - vis).abs()).max(0.0);
    let cursor = focus && i == app.side.sel;

    // selection: edge + ramp while the panel has focus (eased between rows)
    if focus && s > 0.02 {
        widgets::selection(buf, Rect::new(c.edge, y, c.bar - c.edge, 1), s, true, th);
    }
    // active view marker: a dimmer edge, no ramp, unless the cursor sits on it
    if is_active && !(focus && s > 0.5) {
        let edge = if p.is_neon() { th.dim(th.accent, if focus { 0.5 } else { 0.62 }) } else { th.accent };
        cell(buf, c.edge, y, '▌', edge);
    }

    // icon or tree guide
    if let Some(g) = glyph {
        let ink = if is_active {
            th.accent
        } else if cursor {
            p.text
        } else {
            p.faint
        };
        widgets::sprite(buf, c.icon, y, glyphs::glyph(g, Size::Small), ink);
    } else if nested {
        let last = !matches!(items.get(i + 1), Some(SideItem::Playlist(_)));
        let guide = if cursor || is_active { p.faint } else { p.line.mix(p.faint, 0.6) };
        cell(buf, c.icon, y, if last { '└' } else { '├' }, guide);
        cell(buf, c.icon + 1, y, '─', guide);
    }

    // status, right-aligned before the keycap column
    let st = match c.status_end {
        Some(_) => status(app, it),
        None => Status::None,
    };
    let sw = st.width();
    // rows without a keycap run to the keycap's right edge, so playlist
    // counts share one right edge with the digits above
    let status_end = c.status_end.map(|e| if key.is_none() { e + 2 } else { e });
    let text_end = match (status_end, sw) {
        (Some(end), w) if w > 0 => end.saturating_sub(w + 1),
        _ if key.is_none() => c.key + 1,
        _ => c.key.saturating_sub(1),
    };
    if let (Some(end), true) = (status_end, sw > 0) {
        let sx = end - sw;
        match st {
            Status::Dot(k) => cell(buf, sx, y, '●', th.dim(p.ok, k)),
            Status::Count(n) => {
                let col = if is_active || cursor { p.faint.mix(p.muted, 0.5) } else { p.faint };
                put(buf, sx, y, &n, sw, fg(col));
            }
            Status::Sync => {
                put(buf, sx, y, "sync", 4, fg(p.faint));
            }
            Status::Eq => widgets::mini_eq(buf, sx, y, &app.spectrum, th),
            Status::Paused => cell(buf, sx, y, '■', th.accent),
            Status::None => {}
        }
    }

    // label
    let max = text_end.saturating_sub(c.label);
    let style = if cursor || is_active {
        bold(p.text)
    } else if nested {
        fg(p.muted.mix(p.faint, 0.35))
    } else {
        fg(p.muted)
    };
    put(buf, c.label, y, &name, max, style);

    // keycap
    if let Some(k) = key {
        let col = if is_active || cursor { p.muted } else { p.faint };
        let tile = th.bg_rgb().mix(p.text, if is_active || cursor { 0.12 } else { 0.07 });
        put(buf, c.key, y, k, 1, fg(col).bg(tile.color()));
    }
    hits.push((Rect::new(c.x0, y, c.w, 1), Hit::Side(i)));
}

/// Stream quality in the HUD spelling: `flac · 44,1 кГц`, `aac 256`.
fn quality(app: &App) -> Option<(String, bool)> {
    let i = app.snap.info.as_ref()?;
    let codec = i.codec.to_lowercase();
    let s = if i.lossless {
        match i.sample_rate {
            Some(r) => format!("{codec} · {}", text::khz(r)),
            None => codec,
        }
    } else {
        match i.bitrate_kbps {
            Some(b) => format!("{codec} {b}"),
            None => codec,
        }
    };
    Some((s, i.lossless))
}

/// The output device without its host API prefix (`WASAPI · Realtek…` → `Realtek…`).
fn device(app: &App) -> Option<String> {
    let d = app.audio_device.as_deref()?;
    let short = d.rsplit(" · ").next().unwrap_or(d).trim();
    Some(if short.is_empty() { d.to_string() } else { short.to_string() })
}

/// `// система`: account, stream quality, output device.
fn system(app: &App, buf: &mut Buffer, c: &Cols, y: u16) {
    let th = &app.theme;
    let p = th.pal;
    header(buf, c, y, tr!("система", "system", "tizim"), th);
    // a newer release: `↑0.2.3` at the end of the header rule
    if let Some(v) = &app.update_available {
        let note = format!(" ↑{v}");
        let w = text::width(&note) as u16;
        if let Some(x) = c.bar.checked_sub(w).filter(|x| *x > c.label + 7) {
            put(buf, x, y, &note, w, fg(p.ok));
        }
    }
    let val = fg(p.faint.mix(p.muted, 0.45));
    let max = c.bar.saturating_sub(c.label);
    // account
    let kind = app.prov().kind;
    widgets::sprite(buf, c.icon, y + 1, glyphs::brand_on(kind, Size::Small, p.light), p.muted);
    let account = match app.prov().profile() {
        Some(u) => {
            let name = text::clean(&u.display_name).into_owned();
            match u.subscription.as_deref().filter(|s| !s.is_empty()) {
                Some(sub) if text::width(&name) + 3 + text::width(sub) <= max as usize => {
                    format!("{name} · {sub}")
                }
                _ => name,
            }
        }
        None => tr!("вход не выполнен", "not signed in", "kiriş qilinmagan").into(),
    };
    put(buf, c.label, y + 1, &account, max, val);
    // stream quality
    match quality(app) {
        Some((q, lossless)) => {
            let ink = if lossless { th.dim(p.ok, 0.7) } else { p.faint };
            widgets::sprite(buf, c.icon, y + 2, glyphs::glyph(Glyph::Lossless, Size::Small), ink);
            put(buf, c.label, y + 2, &q, max, val);
        }
        None => {
            widgets::sprite(
                buf,
                c.icon,
                y + 2,
                glyphs::glyph(Glyph::Lossless, Size::Small),
                p.line.mix(p.faint, 0.6),
            );
            put(buf, c.label, y + 2, "—", max, fg(p.faint));
        }
    }
    // output device
    widgets::sprite(buf, c.icon, y + 3, glyphs::glyph(Glyph::Volume, Size::Small), p.faint);
    let dev = device(app)
        .unwrap_or_else(|| tr!("устройство не найдено", "no device found", "qurilma topilmadi").into());
    put(buf, c.label, y + 3, &dev, max, val);
}

/// Thin scrollbar on the panel edge: `│` track, `┃` thumb.
#[allow(clippy::too_many_arguments)]
fn scrollbar(buf: &mut Buffer, x: u16, y: u16, h: u16, off: usize, total: usize, focus: bool, th: &Theme) {
    let p = &th.pal;
    if total <= h as usize || h == 0 {
        return;
    }
    let vis = h as usize;
    let len = (vis * vis / total).clamp(1, vis);
    let pos = off * (vis - len) / (total - vis).max(1);
    let thumb = if focus { th.dim(th.accent, 0.6) } else { p.faint };
    for i in 0..h {
        let on = (i as usize) >= pos && (i as usize) < pos + len;
        if on {
            cell(buf, x, y + i, '┃', thumb);
        } else {
            cell(buf, x, y + i, '│', p.line.mix(p.faint, 0.35));
        }
    }
}

/// One-time scanline sweep down the panel when it gets focus: a bright
/// head with a three-row tail, fading as it travels.
fn sweep(app: &App, buf: &mut Buffer, r: Rect) {
    let Some(prog) = app.side_sweep() else { return };
    let th = &app.theme;
    let primary = th.pal.primary;
    let head = r.y as f32 + prog * (r.height as f32 + 3.0) - 1.0;
    for y in r.y..r.bottom() {
        let d = head - y as f32;
        if !(-0.5..=3.0).contains(&d) {
            continue;
        }
        let tail = if d < 0.0 { 0.6 } else { 1.0 - d / 3.2 };
        let k = tail * (1.0 - prog * 0.4);
        for x in r.x + 1..r.right() {
            let Some(c) = buf.cell_mut((x, y)) else { continue };
            if let Some(f) = Rgb::from_color(c.fg) {
                c.set_fg(f.mix(primary, 0.5 * k).color());
            }
            let bg = Rgb::from_color(c.bg).unwrap_or(th.bg_rgb());
            c.set_bg(bg.mix(primary, 0.1 * k).color());
        }
    }
}

/// Draw the panel into `r` (the column left of the separator).
pub fn draw(app: &mut App, buf: &mut Buffer, r: Rect) {
    if r.width < 12 || r.height < 3 {
        return;
    }
    let c = cols(r);
    let wide = c.status_end.is_some();
    let items = app.sidebar_items();
    let mut rows: Vec<Row> = Vec::with_capacity(items.len() + 3);
    rows.push(Row::Header(tr!("библиотека", "library", "kutubxona")));
    for (i, it) in items.iter().enumerate() {
        if matches!(it, SideItem::Queue) {
            rows.push(Row::Gap);
            rows.push(Row::Header(tr!("плеер", "player", "pleyer")));
        }
        rows.push(Row::Item(i));
    }

    // vertical budget: one row of air on top, the system block (gap + header
    // + three lines) and one row of air at the bottom when they fit
    let top = r.y + 1;
    let total = rows.len();
    let sys = wide && (total as u16 + 1 + 5 + 1) <= r.height;
    let list_end = if sys {
        r.bottom() - 6
    } else if total as u16 + 2 <= r.height {
        r.bottom() - 1
    } else {
        r.bottom()
    };
    let mut vis_rows = (list_end - top) as usize;
    // one row short: give up the gap between the groups rather than scroll
    if total > vis_rows && total - 1 <= vis_rows {
        rows.retain(|row| !matches!(row, Row::Gap));
        vis_rows = vis_rows.min(rows.len());
    }
    let total = rows.len();

    // scroll the row list so the cursor stays visible (one row of context)
    let sel_row = rows.iter().position(|row| matches!(row, Row::Item(i) if *i == app.side.sel)).unwrap_or(0);
    let mut off = app.side.offset.min(total.saturating_sub(vis_rows));
    if total > vis_rows {
        if sel_row < off + 1 {
            off = sel_row.saturating_sub(1);
        } else if sel_row + 1 >= off + vis_rows {
            off = (sel_row + 2).saturating_sub(vis_rows);
        }
        off = off.min(total - vis_rows);
    } else {
        off = 0;
    }
    app.side.offset = off;

    let focus = app.focus == Pane::Sidebar;
    let vis = app.side.visual(app.t);
    let mut hits: Vec<(Rect, Hit)> = Vec::with_capacity(items.len() + 1);
    for (k, row) in rows.iter().enumerate().skip(off).take(vis_rows) {
        let y = top + (k - off) as u16;
        match row {
            Row::Gap => {}
            Row::Header(l) => header(buf, &c, y, l, &app.theme),
            Row::Item(i) => item(app, buf, &c, y, &items, *i, focus, vis, &mut hits),
        }
    }
    if total > vis_rows {
        scrollbar(buf, c.bar, top, vis_rows as u16, off, total, focus, &app.theme);
        hits.push((Rect::new(c.bar, top, 1, vis_rows as u16), Hit::SideScroll));
    }
    if sys {
        system(app, buf, &c, list_end + 1);
    }
    sweep(app, buf, r);
    app.hits.extend(hits);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `cargo test -p navo-tui --lib sidebar::tests::dump -- --ignored`: SVGs of
    /// the focused, sweeping, narrow and scrolling panel in `/tmp/navo-shots`.
    #[test]
    #[ignore]
    fn dump() {
        use crate::app::ListState;
        let cases: [(&str, u16, u16, Option<f32>, bool); 5] = [
            ("side-focus", 120, 36, None, false),
            ("side-sweep", 120, 36, Some(0.3), false),
            ("side-narrow-focus", 90, 30, None, false),
            ("side-scroll", 120, 20, None, false),
            ("side-calm-focus", 120, 36, None, true),
        ];
        for (name, w, h, sweep, calm) in cases {
            let opts = crate::SnapshotOptions {
                theme: if calm { navo_core::config::UiTheme::Calm } else { navo_core::config::UiTheme::Neon },
                ..Default::default()
            };
            let mut app = crate::snapshot::snapshot_app(crate::Scene::Home, opts);
            app.focus = Pane::Sidebar;
            app.side = ListState::at(app.side_index(SideItem::Playlist(2)));
            if let Some(p) = sweep {
                app.side_focus_t0 = app.t - p as f64 * SWEEP_SECS;
            }
            let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
            crate::ui::draw(&mut app, &mut buf);
            let svg = crate::buffer_to_svg(&buf, &crate::SvgOptions::default());
            std::fs::create_dir_all("/tmp/navo-shots").ok();
            std::fs::write(format!("/tmp/navo-shots/{name}.svg"), svg).unwrap();
        }
    }

    #[test]
    fn quality_spelling() {
        use navo_core::StreamInfo;
        let mut app = crate::snapshot::snapshot_app(crate::Scene::Home, Default::default());
        app.snap.info = Some(StreamInfo {
            codec: "FLAC".into(),
            bitrate_kbps: None,
            sample_rate: Some(44_100),
            lossless: true,
        });
        assert_eq!(quality(&app).map(|q| q.0).as_deref(), Some("flac · 44,1 кГц"));
        app.snap.info = Some(StreamInfo {
            codec: "AAC".into(),
            bitrate_kbps: Some(256),
            sample_rate: Some(44_100),
            lossless: false,
        });
        assert_eq!(quality(&app).map(|q| q.0).as_deref(), Some("aac 256"));
        app.snap.info = None;
        assert!(quality(&app).is_none());
        app.audio_device = Some("WASAPI · Realtek(R) Audio".into());
        assert_eq!(device(&app).as_deref(), Some("Realtek(R) Audio"));
        app.audio_device = Some("Default".into());
        assert_eq!(device(&app).as_deref(), Some("Default"));
    }
}
