//! Deterministic demo frames for tests, docs and `navo screenshot`.

use crate::app::{App, ListKey, ListState, Load, LoginUi, Pane, View};
use crate::demo::{self, data};
use navo_core::config::{Config, Density, UiTheme};
use navo_core::trf;
use navo_core::{
    AuthState, PlayState, PlaybackSource, PlayerControl, PlayerEvent, PlayerSnapshot, Provider, ProviderKind,
    QueueOrigin, StreamInfo, Track,
};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast;

/// Screens that `render_snapshot` can produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    Home,
    Search,
    Lyrics,
    NowPlaying,
    Login,
    Wave,
    Queue,
    Help,
    Boot,
    Settings,
}

impl Scene {
    pub const ALL: [Scene; 10] = [
        Scene::Home,
        Scene::Search,
        Scene::Lyrics,
        Scene::NowPlaying,
        Scene::Login,
        Scene::Wave,
        Scene::Queue,
        Scene::Help,
        Scene::Boot,
        Scene::Settings,
    ];
    /// CLI id: `home`, `now-playing` …
    pub fn id(self) -> &'static str {
        match self {
            Scene::Home => "home",
            Scene::Search => "search",
            Scene::Lyrics => "lyrics",
            Scene::NowPlaying => "now-playing",
            Scene::Login => "login",
            Scene::Wave => "wave",
            Scene::Queue => "queue",
            Scene::Help => "help",
            Scene::Boot => "boot",
            Scene::Settings => "settings",
        }
    }
}

impl FromStr for Scene {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Scene::ALL
            .into_iter()
            .find(|sc| sc.id() == s.trim().to_ascii_lowercase().replace('_', "-"))
            .ok_or_else(|| trf!("неизвестная сцена: {s}", "unknown scene: {s}", "nomaʼlum sahna: {s}"))
    }
}

/// A player frozen at one moment.
struct StillPlayer {
    snap: PlayerSnapshot,
    t: f64,
    tx: broadcast::Sender<PlayerEvent>,
}

impl PlayerControl for StillPlayer {
    fn load(&self, _: PlaybackSource, _: Option<Duration>, _: bool) {}
    fn play(&self) {}
    fn pause(&self) {}
    fn toggle(&self) {}
    fn stop(&self) {}
    fn seek(&self, _: Duration) {}
    fn set_volume(&self, _: f32) {}
    fn snapshot(&self) -> PlayerSnapshot {
        self.snap.clone()
    }
    fn spectrum(&self, bands: &mut [f32]) {
        demo::synth_spectrum(self.t, bands);
    }
    fn subscribe(&self) -> broadcast::Receiver<PlayerEvent> {
        self.tx.subscribe()
    }
}

const T: f64 = 1000.0;

fn find(tracks: &[Track], id: &str) -> usize {
    tracks.iter().position(|t| t.id == id).unwrap_or(0)
}

/// Knobs for [`render_snapshot_with`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SnapshotOptions {
    pub theme: UiTheme,
    pub density: Density,
    /// Encode covers as Sixel (assuming a 10×20 px font) instead of half blocks.
    /// Only for tests: the SVG renderer cannot draw escape sequences.
    pub sixel: bool,
}

/// Render a scene of the demo at a fixed moment. Same input → same buffer.
pub fn render_snapshot(scene: Scene, width: u16, height: u16) -> Buffer {
    render_snapshot_with(scene, width, height, SnapshotOptions::default())
}

/// [`render_snapshot`] with a theme / density choice.
pub fn render_snapshot_with(scene: Scene, width: u16, height: u16, opts: SnapshotOptions) -> Buffer {
    let mut buf = Buffer::empty(Rect::new(0, 0, width, height));
    let mut app = snapshot_app(scene, opts);
    crate::ui::draw(&mut app, &mut buf);
    buf
}

/// The demo [`App`] of a scene, ready to draw (also used by tests that look
/// at the mouse hit areas).
pub(crate) fn snapshot_app(scene: Scene, opts: SnapshotOptions) -> App {
    let kinds = [ProviderKind::Yandex, ProviderKind::Spotify];
    let providers: Vec<Arc<dyn Provider>> = vec![
        Arc::new(demo::DemoProvider::new(kinds[0], true)),
        Arc::new(demo::DemoProvider::new(kinds[1], false)),
    ];
    let mut config = Config::default();
    config.ui.transparent = true;
    config.ui.theme = opts.theme;
    config.ui.density = opts.density;
    let kind = kinds[0];
    let liked = data::liked(kind);

    // what is playing, and where
    let (tracks, start, origin, pos_s): (Vec<Track>, usize, QueueOrigin, u64) = match scene {
        Scene::Lyrics => (liked.clone(), find(&liked, "a1-1"), QueueOrigin::Liked, 41),
        Scene::NowPlaying => (liked.clone(), find(&liked, "a3-2"), QueueOrigin::Liked, 33),
        Scene::Wave => (demo::wave_tracks(kind, 0, 8), 1, QueueOrigin::Wave, 96),
        Scene::Queue => {
            let t = data::playlist_tracks(kind, "p3");
            (t, 3, QueueOrigin::Playlist("Ночная дорога".into()), 128)
        }
        Scene::Search => (liked.clone(), find(&liked, "a6-0"), QueueOrigin::Liked, 71),
        _ => (liked.clone(), 2, QueueOrigin::Liked, 83),
    };
    let current = tracks.get(start).cloned();
    let snap = PlayerSnapshot {
        state: PlayState::Playing,
        position: Duration::from_secs(pos_s),
        duration: current.as_ref().map(Track::duration),
        volume: 0.7,
        info: Some(StreamInfo {
            codec: "FLAC".into(),
            bitrate_kbps: None,
            sample_rate: Some(44_100),
            lossless: true,
        }),
        buffered: 1.0,
    };
    let (tx, _) = broadcast::channel(4);
    let player = Arc::new(StillPlayer { snap: snap.clone(), t: 12.37, tx });
    let mut app =
        App::new(providers, player.clone(), Arc::new(navo_core::platform::NoPlatform), config, None, None);
    app.art = crate::app::ArtKind::Blocks;
    if opts.sixel {
        use ratatui_image::picker::{Picker, ProtocolType};
        // `halfblocks()` assumes a 10×20 px font; a 4×2-cell thumbnail is 40×40 px
        let mut picker = Picker::halfblocks();
        picker.set_protocol_type(ProtocolType::Sixel);
        app.picker = Some(picker);
        app.art = crate::app::ArtKind::Sixel;
    }
    app.t = T;
    app.audio_device = Some("WASAPI · Realtek(R) Audio".into());

    // provider state as if everything had loaded
    {
        let p = &mut app.providers[0];
        p.auth = Some(AuthState::LoggedIn(demo::profile()));
        p.lists.insert(ListKey::Liked, Load::Ready(std::sync::Arc::new(liked.clone())));
        p.titles.insert(ListKey::Liked, "Любимое".into());
        p.playlists = Load::Ready(data::playlists(kind));
        app.providers[1].auth = Some(AuthState::LoggedOut);
    }
    app.queue.replace(tracks, start, origin);
    app.now = current.clone();
    if let Some(t) = &current {
        if let Some(u) = t.cover_url.clone() {
            app.request_cover(&u);
            if let Some(a) = app.covers.ready(&u).and_then(|c| c.accent) {
                let pal = app.theme.pal;
                let a = pal.adapt_accent(a);
                app.theme = crate::theme::Theme::with_palette(pal, a, true, app.theme.animations);
            }
        }
        app.lyrics.insert(t.key(), Load::Ready(data::lyrics(&t.id).map(std::sync::Arc::new)));
    }
    app.snap = snap.clone();
    app.pos = snap.position;
    demo::synth_spectrum(12.37, &mut app.spectrum);
    let mut peaks = app.spectrum.clone();
    for (i, p) in peaks.iter_mut().enumerate() {
        *p = (*p + 0.12 + 0.08 * ((i as f32) * 0.7).sin().abs()).min(1.0);
    }
    app.peaks = peaks;
    app.level = 0.6;
    if let Some(Some(idx)) =
        current.as_ref().and_then(|t| data::lyrics(&t.id)).map(|l| l.line_at(snap.position))
    {
        app.lyric_scroll = idx as f32;
    }

    let side_liked = app.side_index(crate::app::SideItem::Liked);
    app.side = ListState::at(side_liked);
    match scene {
        Scene::Home | Scene::Help => {
            app.view = View::Tracks(ListKey::Liked);
            app.lists.insert(app.list_key(), ListState::at(5));
            app.help = scene == Scene::Help;
        }
        Scene::Search => {
            app.view = View::Search;
            let s = &mut app.providers[0].search;
            s.query = "свет".into();
            s.shown = "свет".into();
            s.results = Load::Ready(demo::search(kind, "свет"));
            app.lists.insert(app.list_key(), ListState::at(1));
        }
        Scene::Lyrics => {
            app.view = View::Lyrics;
            app.side = ListState::at(app.side_index(crate::app::SideItem::Lyrics));
        }
        Scene::NowPlaying => {
            app.fullscreen = true;
        }
        Scene::Login => {
            app.view = View::Login;
            let p = &mut app.providers[0];
            p.auth = Some(AuthState::LoggedOut);
            p.lists.clear();
            p.playlists = Load::Idle;
            p.login =
                LoginUi::Flow { flow: demo::demo_device_flow(), started: T - 28.0, next_poll: f64::MAX };
            app.queue = navo_core::Queue::new();
            app.now = None;
            app.snap = PlayerSnapshot { volume: 0.7, ..Default::default() };
            app.pos = Duration::ZERO;
            app.spectrum.fill(0.0);
            let pal = app.theme.pal;
            app.theme = crate::theme::Theme::with_palette(pal, pal.accent, true, app.theme.animations);
        }
        Scene::Wave => {
            app.view = View::Wave;
            app.side = ListState::at(app.side_index(crate::app::SideItem::Wave));
            app.lists.insert(app.list_key(), ListState::at(1));
        }
        Scene::Queue => {
            app.view = View::Queue;
            app.side = ListState::at(app.side_index(crate::app::SideItem::Queue));
            app.lists.insert(app.list_key(), ListState::at(3));
        }
        Scene::Boot => {
            // 0.78 s into the 0.9 s sequence: wordmark revealed, log lines typing
            app.boot = Some(T - 0.78);
        }
        Scene::Settings => {
            app.open_settings();
            app.lists.insert(app.list_key(), ListState::at(0));
        }
    }
    app.focus = Pane::Main;
    app
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{AppEvent, Hit};
    use ratatui::buffer::CellDiffOption;
    use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
    use std::collections::BTreeSet;

    fn key(app: &mut App, code: KeyCode) {
        app.on_event(AppEvent::Term(Event::Key(KeyEvent::new(code, KeyModifiers::NONE))));
    }

    /// One frame the way the runtime produces it: a fresh (reset) buffer,
    /// the clock a second later so every easing has settled.
    fn frame(app: &mut App, area: Rect) -> Buffer {
        let mut buf = Buffer::empty(area);
        app.t += 1.0;
        crate::ui::draw(app, &mut buf);
        buf
    }

    /// Cells that belong to a Sixel image: the anchor (`ForcedWidth`) and the
    /// covered cells (`Skip`).
    fn image_cells(buf: &Buffer) -> BTreeSet<(u16, u16)> {
        let mut out = BTreeSet::new();
        for y in buf.area.top()..buf.area.bottom() {
            for x in buf.area.left()..buf.area.right() {
                if buf[(x, y)].diff_option != CellDiffOption::None {
                    out.insert((x, y));
                }
            }
        }
        out
    }

    fn anchors(buf: &Buffer) -> Vec<(u16, u16)> {
        image_cells(buf)
            .into_iter()
            .filter(|&(x, y)| matches!(buf[(x, y)].diff_option, CellDiffOption::ForcedWidth(_)))
            .collect()
    }

    /// The rectangles the images in `buf` cover: from each anchor, the run of
    /// skipped cells to the right and the run of skipped anchor-column cells
    /// below (a thumbnail directly under another starts with its own anchor,
    /// so the run stops there).
    fn image_rects(buf: &Buffer) -> Vec<Rect> {
        let is_skip =
            |x: u16, y: u16| buf.cell((x, y)).is_some_and(|c| matches!(c.diff_option, CellDiffOption::Skip));
        anchors(buf)
            .into_iter()
            .map(|(ax, ay)| {
                let w = 1 + (ax + 1..buf.area.right()).take_while(|&x| is_skip(x, ay)).count() as u16;
                let h = 1 + (ay + 1..buf.area.bottom()).take_while(|&y| is_skip(ax, y)).count() as u16;
                Rect::new(ax, ay, w, h)
            })
            .collect()
    }

    /// Sixel thumbnails never leave stale pixels: every cell that was part
    /// of an image in frame N and is not in frame N+1 is in the diff the
    /// terminal receives (so Windows Terminal erases the pixels), an image
    /// that stays put is not re-sent, and a different image on the same
    /// cells is.
    #[test]
    fn sixel_cells_are_written_when_they_stop_being_images() {
        let area = Rect::new(0, 0, 120, 36);
        let opts = SnapshotOptions { sixel: true, ..Default::default() };
        let mut app = snapshot_app(Scene::Home, opts);
        let mut prev = frame(&mut app, area);
        let anchors0 = anchors(&prev);
        // player-bar cover + a screen of thumbnails, all as Sixel
        assert!(anchors0.len() >= 9, "{} images in the first frame", anchors0.len());
        let steps: Vec<(&str, Vec<KeyCode>)> = vec![
            ("down", vec![KeyCode::Char('j')]),
            ("down x3", vec![KeyCode::Char('j'); 3]),
            ("up", vec![KeyCode::Up]),
            ("page down", vec![KeyCode::PageDown]),
            ("end", vec![KeyCode::Char('G')]),
            ("home", vec![KeyCode::Char('g')]),
            ("page down x2", vec![KeyCode::PageDown; 2]),
            ("help open", vec![KeyCode::Char('?')]),
            ("help close", vec![KeyCode::Esc]),
            ("compact", vec![KeyCode::Char('d')]),
            ("comfortable", vec![KeyCode::Char('d')]),
            ("playlists", vec![KeyCode::Char('3')]),
            ("playlists down", vec![KeyCode::Char('j')]),
            ("queue", vec![KeyCode::Char('4')]),
            ("lyrics", vec![KeyCode::Char('5')]),
            ("liked", vec![KeyCode::Char('2')]),
            ("fullscreen", vec![KeyCode::Char('f')]),
            ("back", vec![KeyCode::Esc]),
            ("covers off", vec![KeyCode::Char('a'), KeyCode::Char('a')]),
            ("covers sixel", vec![KeyCode::Char('a')]),
        ];
        let mut resent_same = 0;
        let mut resent_changed = 0;
        let mut erased = 0;
        for (label, keys) in steps {
            for k in keys {
                key(&mut app, k);
            }
            app.force_redraw = false;
            let next = frame(&mut app, area);
            let diff: BTreeSet<(u16, u16)> = prev.diff(&next).into_iter().map(|(x, y, _)| (x, y)).collect();
            let (was, now) = (image_cells(&prev), image_cells(&next));
            for &(x, y) in was.difference(&now) {
                erased += 1;
                assert!(
                    diff.contains(&(x, y)),
                    "{label}: cell ({x},{y}) was an image cell and is now {:?} but is not written",
                    next[(x, y)]
                );
            }
            // skipped cells are never written: they must be covered by an
            // image whose anchor is sent (or already on screen)
            let rects = image_rects(&next);
            for &(x, y) in &now {
                if matches!(next[(x, y)].diff_option, CellDiffOption::Skip) {
                    let covered = rects.iter().any(|r| r.contains((x, y).into()));
                    assert!(covered, "{label}: orphan skip cell ({x},{y})");
                }
            }
            for r in &rects {
                assert!(r.width >= 4 && r.height >= 2, "{label}: image {r:?} is too small");
            }
            for &(x, y) in &anchors(&next) {
                let same = prev[(x, y)] == next[(x, y)];
                match (same, diff.contains(&(x, y))) {
                    (true, false) => resent_same += 1,
                    (false, true) => resent_changed += 1,
                    (true, true) => panic!("{label}: unchanged image at ({x},{y}) re-sent"),
                    (false, false) => panic!("{label}: changed image at ({x},{y}) not sent"),
                }
            }
            if label == "help open" {
                assert!(now.is_empty(), "no Sixel under the help overlay");
            }
            if label == "compact" || label == "lyrics" || label == "covers off" {
                // only the player-bar cover may remain
                assert!(anchors(&next).len() <= 1, "{label}: {} images", anchors(&next).len());
            }
            prev = next;
        }
        eprintln!("erased {erased} image cells, re-sent {resent_changed} images, kept {resent_same}");
        assert!(erased > 100, "image cells were released during the walk");
        assert!(resent_same > 0, "some images stayed in place without a re-send");
        assert!(resent_changed > 0, "scrolling re-sent changed images");
    }

    /// Every scene renders in every pack at a few sizes without a panic.
    /// Light packs paint every cell: no `Color::Reset` background is left
    /// anywhere (the terminal behind navo is dark), including under the
    /// help overlay, the covers and the sign-in QR code.
    #[test]
    fn every_scene_in_every_pack() {
        use ratatui::style::Color;
        for theme in UiTheme::ALL {
            for scene in Scene::ALL {
                for (w, h, sixel) in [(120u16, 36u16, false), (120, 36, true), (80, 24, false)] {
                    {
                        let opts = SnapshotOptions { theme, density: Density::Comfortable, sixel };
                        let b = render_snapshot_with(scene, w, h, opts);
                        if theme.is_light() {
                            for y in 0..h {
                                for x in 0..w {
                                    assert_ne!(
                                        b[(x, y)].bg,
                                        Color::Reset,
                                        "{theme:?} {scene:?} {w}x{h} sixel={sixel}: reset background at ({x},{y})"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// The settings screen: `o` opens it and Esc brings the previous view
    /// back; ← → step the row under the cursor; the theme row recolours the
    /// whole UI and the gallery is clickable; rows that do not apply in the
    /// current pack are inert; the `v` / `a` / `d` keys land in the config.
    #[test]
    fn settings_screen_changes_and_mirrors_the_config() {
        use crate::app::{ArtKind, Setting, SideItem};
        use navo_core::config::{ArtMode, Density as D, UiTheme as T, VisualizerStyle as V};
        let area = Rect::new(0, 0, 120, 36);
        let mut app = snapshot_app(Scene::Queue, SnapshotOptions::default());
        assert!(app.sidebar_items().contains(&SideItem::Settings));
        key(&mut app, KeyCode::Char('o'));
        assert_eq!(app.view, View::Settings);
        let buf = frame(&mut app, area);
        let rows = app.hits.iter().filter(|(_, h)| matches!(h, Hit::Row(_))).count();
        assert_eq!(rows, Setting::ALL.len(), "every row is clickable");
        let packs = app.hits.iter().filter(|(_, h)| matches!(h, Hit::Pack(_))).count();
        assert_eq!(packs, T::ALL.len(), "every pack in the gallery is clickable");
        let text: String = buf.content.iter().map(|c| c.symbol()).collect();
        for s in [
            "настройки",
            "язык · language · til",
            "язык интерфейса",
            "Русский",
            "тема",
            "Неон",
            "neon",
            "paper",
            "Бумага",
            "прозрачный фон",
        ] {
            assert!(text.contains(s), "missing {s:?}");
        }

        // the language row comes first (switching it is tested in tests/lang.rs:
        // the language is process-wide)
        assert_eq!(app.current_setting(), Setting::Language);
        app.lists.insert(app.list_key(), ListState::at(1));

        // the theme row: → walks the packs and recolours the UI at once
        assert_eq!(app.current_setting(), Setting::Theme);
        key(&mut app, KeyCode::Right);
        assert_eq!(app.config.ui.theme, T::Calm);
        assert_eq!(app.theme.pal.kind, T::Calm);
        key(&mut app, KeyCode::Left);
        key(&mut app, KeyCode::Left);
        assert_eq!(app.config.ui.theme, T::Pastel, "wraps around");
        assert!(!app.theme.transparent, "light packs never show the terminal through");
        let buf = frame(&mut app, area);
        assert!(buf.content.iter().all(|c| c.bg != ratatui::style::Color::Reset));
        // the transparent row is inert on a light pack, the boot row too
        app.lists.insert(app.list_key(), ListState::at(3));
        assert_eq!(app.current_setting(), Setting::Transparent);
        assert!(!app.setting_enabled(Setting::Transparent) && !app.setting_enabled(Setting::Boot));
        key(&mut app, KeyCode::Right);
        assert!(app.config.ui.transparent, "untouched");
        // a click in the gallery picks a pack directly
        let (r, _) = app
            .hits
            .iter()
            .find(|(_, h)| *h == Hit::Pack(T::ALL.iter().position(|t| *t == T::Amber).unwrap()))
            .cloned()
            .unwrap();
        app.on_event(AppEvent::Term(Event::Mouse(ratatui::crossterm::event::MouseEvent {
            kind: ratatui::crossterm::event::MouseEventKind::Down(
                ratatui::crossterm::event::MouseButton::Left,
            ),
            column: r.x + 3,
            row: r.y,
            modifiers: KeyModifiers::NONE,
        })));
        assert_eq!(app.config.ui.theme, T::Amber);
        assert!(app.theme.transparent, "dark pack: the config's transparency applies again");
        assert!(app.setting_enabled(Setting::Transparent) && app.setting_enabled(Setting::Boot));
        key(&mut app, KeyCode::Right);
        assert!(!app.config.ui.transparent && !app.theme.transparent);

        // other rows: Enter steps forward, the runtime state follows
        app.lists.insert(app.list_key(), ListState::at(6));
        assert_eq!(app.current_setting(), Setting::Density);
        key(&mut app, KeyCode::Enter);
        assert_eq!((app.density, app.config.ui.density), (D::Compact, D::Compact));
        app.lists.insert(app.list_key(), ListState::at(7));
        key(&mut app, KeyCode::Right);
        assert_eq!((app.viz, app.config.ui.visualizer), (V::Mirror, V::Mirror));
        app.lists.insert(app.list_key(), ListState::at(8));
        key(&mut app, KeyCode::Right);
        assert_eq!(app.config.ui.art, ArtMode::Sixel);
        assert_eq!(app.art, ArtKind::Blocks, "no picker: blocks until a restart");
        key(&mut app, KeyCode::Right);
        key(&mut app, KeyCode::Right);
        assert_eq!((app.config.ui.art, app.art), (ArtMode::Off, ArtKind::Off));
        app.lists.insert(app.list_key(), ListState::at(4));
        key(&mut app, KeyCode::Right);
        assert!(!app.config.ui.animations && !app.theme.animations);

        // Esc returns to the queue; `o` toggles
        key(&mut app, KeyCode::Esc);
        assert_eq!(app.view, View::Queue);
        key(&mut app, KeyCode::Char('o'));
        assert_eq!(app.view, View::Settings);
        key(&mut app, KeyCode::Char('o'));
        assert_eq!(app.view, View::Queue);

        // the old keys keep the config in step
        key(&mut app, KeyCode::Char('v'));
        assert_eq!(app.config.ui.visualizer, V::Wave);
        key(&mut app, KeyCode::Char('d'));
        assert_eq!(app.config.ui.density, D::Comfortable);
        key(&mut app, KeyCode::Char('a'));
        assert_eq!((app.config.ui.art, app.art), (ArtMode::Blocks, ArtKind::Blocks));

        // a logged-out provider can still open the settings
        app.providers[0].auth = Some(navo_core::AuthState::LoggedOut);
        key(&mut app, KeyCode::Char('o'));
        assert_eq!(app.view, View::Settings);
        let _ = frame(&mut app, area);
        key(&mut app, KeyCode::Esc);
        assert_eq!(app.view, View::Queue);
    }

    /// Half blocks are the fallback: no picker → no image cells at all.
    #[test]
    fn blocks_mode_has_no_image_cells() {
        let b = render_snapshot(Scene::Home, 120, 36);
        assert!(image_cells(&b).is_empty());
    }

    /// Mouse hit areas match what is drawn: rows don't overlap, transport
    /// sprites are two rows tall, everything is inside the screen.
    #[test]
    fn hit_areas_match_the_layout() {
        for density in [Density::Comfortable, Density::Compact] {
            let mut app =
                snapshot_app(Scene::Home, SnapshotOptions { theme: UiTheme::Neon, density, sixel: false });
            let area = Rect::new(0, 0, 120, 36);
            let mut buf = Buffer::empty(area);
            crate::ui::draw(&mut app, &mut buf);
            let rows: Vec<Rect> =
                app.hits.iter().filter(|(_, h)| matches!(h, Hit::Row(_))).map(|(r, _)| *r).collect();
            assert!(rows.len() >= 8, "{density:?}: {} rows", rows.len());
            let rh = if density == Density::Comfortable { 2 } else { 1 };
            for (i, r) in rows.iter().enumerate() {
                assert_eq!(r.height, rh, "{density:?} row {i}");
                assert!(area.union(*r) == area, "row {i} outside the screen: {r:?}");
                if let Some(next) = rows.get(i + 1) {
                    assert_eq!(next.y, r.y + rh, "rows are contiguous");
                }
                // the row's text really is on that line
                let line: String = (r.x..r.right()).map(|x| buf[(x, r.y)].symbol().to_string()).collect();
                assert!(line.trim().len() > 4, "row {i} is empty: {line:?}");
            }
            for want in
                [Hit::Prev, Hit::Toggle, Hit::Next, Hit::Shuffle, Hit::Repeat, Hit::Progress, Hit::Volume]
            {
                let (r, _) = app.hits.iter().find(|(_, h)| *h == want).unwrap_or_else(|| panic!("{want:?}"));
                assert!(area.union(*r) == area);
                if matches!(want, Hit::Prev | Hit::Toggle | Hit::Next) {
                    assert_eq!(r.height, 2, "{want:?} is a two-row sprite");
                    assert!(r.width >= 3);
                    // a sprite cell is drawn inside the hit rect
                    let drawn =
                        (r.x..r.right()).any(|x| (r.y..r.bottom()).any(|y| buf[(x, y)].symbol() != " "));
                    assert!(drawn, "{want:?} not drawn");
                }
            }
            // provider tabs and the help keycap are clickable
            assert!(app.hits.iter().any(|(_, h)| *h == Hit::Provider(1)));
            assert!(app.hits.iter().any(|(_, h)| *h == Hit::Help));
            check_sidebar_hits(&app, &buf, &rows, density);
        }
    }

    /// Sidebar hits: one per item in order, one row tall, with text on the
    /// line, left of the track rows.
    fn check_sidebar_hits(app: &App, buf: &Buffer, rows: &[Rect], label: impl std::fmt::Debug) {
        let side: Vec<(Rect, usize)> = app
            .hits
            .iter()
            .filter_map(|(r, h)| match h {
                Hit::Side(i) => Some((*r, *i)),
                _ => None,
            })
            .collect();
        let n = app.sidebar_items().len();
        assert_eq!(side.len(), n, "{label:?}: every sidebar item is clickable");
        for (k, (r, i)) in side.iter().enumerate() {
            assert_eq!(*i, k, "{label:?}: sidebar hits are in item order");
            assert_eq!(r.height, 1);
            assert!(buf.area.union(*r) == buf.area, "{label:?}: sidebar hit {i} outside the screen");
            if let Some(first) = rows.first() {
                assert!(r.right() < first.x, "{label:?}: sidebar hit {i} overlaps the list: {r:?}");
            }
            let line: String = (r.x..r.right()).map(|x| buf[(x, r.y)].symbol().to_string()).collect();
            assert!(line.trim().chars().count() > 2, "{label:?}: sidebar item {i} is empty: {line:?}");
            if let Some((next, _)) = side.get(k + 1) {
                assert!(next.y > r.y, "{label:?}: sidebar rows are top to bottom");
            }
        }
    }

    /// The sidebar keeps its hit areas in the narrow layout, grows a
    /// clickable scrollbar when the tree does not fit, and is gone below
    /// 80 columns.
    #[test]
    fn sidebar_hits_at_small_sizes() {
        for (w, h, scroll) in [(100u16, 30u16, false), (80, 24, false), (120, 20, true), (90, 18, true)] {
            let mut app = snapshot_app(Scene::Home, SnapshotOptions::default());
            app.focus = Pane::Sidebar;
            let area = Rect::new(0, 0, w, h);
            let mut buf = Buffer::empty(area);
            crate::ui::draw(&mut app, &mut buf);
            let rows: Vec<Rect> =
                app.hits.iter().filter(|(_, h)| matches!(h, Hit::Row(_))).map(|(r, _)| *r).collect();
            assert!(!rows.is_empty(), "{w}x{h}: the list is still there");
            if scroll {
                // only the visible items get hits
                let side = app.hits.iter().filter(|(_, h)| matches!(h, Hit::Side(_))).count();
                assert!(side >= 3 && side < app.sidebar_items().len(), "{w}x{h}: {side} visible items");
                let (r, _) = app
                    .hits
                    .iter()
                    .find(|(_, h)| *h == Hit::SideScroll)
                    .unwrap_or_else(|| panic!("{w}x{h}: scrollbar hit"));
                assert_eq!(r.width, 1);
                assert!(r.height >= 3);
                let thumb = (r.y..r.bottom()).filter(|y| buf[(r.x, *y)].symbol() == "┃").count();
                assert!(thumb >= 1 && thumb < r.height as usize, "{w}x{h}: thumb {thumb} of {}", r.height);
            } else {
                check_sidebar_hits(&app, &buf, &rows, (w, h));
                assert!(!app.hits.iter().any(|(_, h)| *h == Hit::SideScroll), "{w}x{h}: no scrollbar");
            }
        }
        let mut app = snapshot_app(Scene::Home, SnapshotOptions::default());
        let mut buf = Buffer::empty(Rect::new(0, 0, 70, 20));
        crate::ui::draw(&mut app, &mut buf);
        assert!(!app.hits.iter().any(|(_, h)| matches!(h, Hit::Side(_) | Hit::SideScroll)));
    }

    /// A newer release: a status line and `↑version` in the sidebar header.
    #[test]
    fn update_notice() {
        let mut app = snapshot_app(Scene::Home, SnapshotOptions::default());
        let text = |buf: &Buffer| buf.content.iter().map(|c| c.symbol()).collect::<String>();
        let area = Rect::new(0, 0, 120, 36);
        assert!(!text(&frame(&mut app, area)).contains("↑0.9.0"));
        app.on_event(AppEvent::UpdateAvailable("0.9.0".into()));
        let shown = text(&frame(&mut app, area));
        assert!(shown.contains("↑0.9.0"), "sidebar note");
        assert!(shown.contains("navo update"), "status line");
    }

    /// `l` keeps «Любимое» in step: a new like goes on top, an unlike takes
    /// the track out (struck out in place while the list is on screen), a
    /// refused request undoes it, and a background re-read keeps the cursor.
    #[test]
    fn likes_update_the_liked_list() {
        use ratatui::style::Modifier;
        let mut app = snapshot_app(Scene::Home, SnapshotOptions::default());
        let liked = |app: &App| app.providers[0].lists[&ListKey::Liked].ready().unwrap().clone();
        let sel_key = format!("{}/liked", ProviderKind::Yandex.id());
        let sel = |app: &App| app.lists[&sel_key].sel;
        let n0 = liked(&app).len();

        // like the playing track from another view: it goes on top, highlighted
        let mut fresh = liked(&app)[0].clone();
        fresh.id = "fresh-1".into();
        fresh.liked = Some(false);
        app.now = Some(fresh.clone());
        app.view = View::Lyrics;
        key(&mut app, KeyCode::Char('l'));
        let l = liked(&app);
        assert_eq!((l.len(), l[0].id.as_str(), l[0].liked), (n0 + 1, "fresh-1", Some(true)));
        assert_eq!(sel(&app), 0);
        assert_eq!(app.providers[0].likes_pending, 1);
        app.on_event(AppEvent::Liked(0, fresh.clone(), true, Ok(())));
        assert_eq!(app.providers[0].likes_pending, 0);

        // unlike it away from the list: it leaves; the service refuses: it is back
        key(&mut app, KeyCode::Char('l'));
        assert_eq!(liked(&app).len(), n0);
        app.on_event(AppEvent::Liked(0, fresh.clone(), false, Err("нет сети".into())));
        assert_eq!(liked(&app)[0].id, "fresh-1");
        assert_eq!(app.now.as_ref().unwrap().liked, Some(true));

        // unlike inside «Любимое»: the row stays, struck out; `l` again undoes it
        let area = Rect::new(0, 0, 120, 36);
        app.view = View::Tracks(ListKey::Liked);
        app.lists.insert(sel_key.clone(), ListState::at(3));
        let struck = |buf: &Buffer| buf.content.iter().any(|c| c.modifier.contains(Modifier::CROSSED_OUT));
        assert!(!struck(&frame(&mut app, area)));
        let (third, fourth) = (liked(&app)[3].id.clone(), liked(&app)[4].id.clone());
        key(&mut app, KeyCode::Char('l'));
        let l = liked(&app);
        assert_eq!((l.len(), l[3].id.clone(), l[3].liked), (n0 + 1, third.clone(), Some(false)));
        assert!(struck(&frame(&mut app, area)));
        key(&mut app, KeyCode::Char('l'));
        assert_eq!(liked(&app)[3].liked, Some(true));
        assert!(!struck(&frame(&mut app, area)));
        key(&mut app, KeyCode::Char('l'));
        // opening the list again drops it; the cursor is on the next track
        key(&mut app, KeyCode::Char('2'));
        let l = liked(&app);
        assert_eq!(l.len(), n0);
        assert!(l.iter().all(|t| t.id != third));
        assert_eq!(l[sel(&app)].id, fourth);

        // a re-read that started before a toggle is dropped; a current one is
        // swapped in with the highlight still on the same track
        app.providers[0].likes_pending = 0;
        let rev = app.providers[0].liked_rev;
        let mut re = (*liked(&app)).clone();
        let mut phone = re[0].clone();
        phone.id = "phone-1".into();
        re.insert(0, phone);
        app.on_event(AppEvent::LikedSync(0, rev - 1, Ok(re.clone())));
        assert_eq!(liked(&app).len(), n0);
        app.on_event(AppEvent::LikedSync(0, rev, Ok(re)));
        let l = liked(&app);
        assert_eq!((l.len(), l[0].id.as_str()), (n0 + 1, "phone-1"));
        assert_eq!(l[sel(&app)].id, fourth);
    }
}

/// `cargo test -p navo-tui --lib bench -- --ignored --nocapture`: draw cost
/// per frame of the busiest scenes (debug build, no terminal output).
#[cfg(test)]
mod bench {
    use super::*;
    #[test]
    #[ignore]
    fn frame_time() {
        let variants = [
            ("home comfortable", Scene::Home, SnapshotOptions::default()),
            (
                "home compact",
                Scene::Home,
                SnapshotOptions { density: Density::Compact, ..Default::default() },
            ),
            ("now playing", Scene::NowPlaying, SnapshotOptions::default()),
            ("queue", Scene::Queue, SnapshotOptions::default()),
        ];
        for (label, scene, opts) in variants {
            let mut app = snapshot_app(scene, opts);
            let mut buf = Buffer::empty(Rect::new(0, 0, 120, 36));
            // warm up: the first frame synthesises the demo covers
            crate::ui::draw(&mut app, &mut buf);
            let n = 400;
            let t0 = std::time::Instant::now();
            // NAVO_PACED=1 sleeps a frame period between draws, like the real
            // loop does: the core clocks down and caches cool, which makes a
            // frame several times more expensive than in a tight loop.
            let paced = std::env::var_os("NAVO_PACED").is_some();
            let mut busy = std::time::Duration::ZERO;
            for i in 0..n {
                if paced {
                    std::thread::sleep(std::time::Duration::from_millis(33));
                }
                app.t = T + i as f64 / 30.0;
                let t1 = std::time::Instant::now();
                crate::ui::draw(&mut app, &mut buf);
                busy += t1.elapsed();
            }
            let _ = t0;
            eprintln!(
                "{label}: {:.3} ms/frame{}",
                busy.as_secs_f64() * 1000.0 / n as f64,
                if paced { " (paced)" } else { "" }
            );
        }
    }

    /// Whole-frame cost as the runtime pays it: tick + draw + diff + escape
    /// codes into a sink (no pty).
    #[test]
    #[ignore]
    fn frame_time_terminal() {
        use ratatui::Terminal;
        use ratatui::backend::CrosstermBackend;
        for (label, scene) in [("home", Scene::Home), ("now playing", Scene::NowPlaying)] {
            let mut app = snapshot_app(scene, SnapshotOptions::default());
            let mut term = Terminal::new(CrosstermBackend::new(std::io::sink())).unwrap();
            term.resize(Rect::new(0, 0, 120, 36)).unwrap();
            term.draw(|f| crate::ui::draw(&mut app, f.buffer_mut())).unwrap();
            let n = 400;
            let mut tick = 0.0;
            let mut draw = 0.0;
            for i in 0..n {
                let t0 = std::time::Instant::now();
                app.tick(T + i as f64 / 30.0);
                tick += t0.elapsed().as_secs_f64();
                let t0 = std::time::Instant::now();
                term.draw(|f| crate::ui::draw(&mut app, f.buffer_mut())).unwrap();
                draw += t0.elapsed().as_secs_f64();
            }
            eprintln!(
                "{label}: tick {:.3} ms, draw+diff {:.3} ms per frame",
                tick * 1000.0 / n as f64,
                draw * 1000.0 / n as f64
            );
        }
    }
}
