//! Deterministic demo frames for tests, docs and `navo screenshot`.

use crate::app::{App, ListKey, ListState, Load, LoginUi, Pane, View};
use crate::demo::{self, data};
use navo_core::config::Config;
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
}

impl Scene {
    pub const ALL: [Scene; 8] = [
        Scene::Home,
        Scene::Search,
        Scene::Lyrics,
        Scene::NowPlaying,
        Scene::Login,
        Scene::Wave,
        Scene::Queue,
        Scene::Help,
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
        }
    }
}

impl FromStr for Scene {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Scene::ALL
            .into_iter()
            .find(|sc| sc.id() == s.trim().to_ascii_lowercase().replace('_', "-"))
            .ok_or_else(|| format!("неизвестная сцена: {s}"))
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

/// Render a scene of the demo at a fixed moment. Same input → same buffer.
pub fn render_snapshot(scene: Scene, width: u16, height: u16) -> Buffer {
    let kinds = [ProviderKind::Yandex, ProviderKind::Spotify];
    let providers: Vec<Arc<dyn Provider>> = vec![
        Arc::new(demo::DemoProvider::new(kinds[0], true)),
        Arc::new(demo::DemoProvider::new(kinds[1], false)),
    ];
    let mut config = Config::default();
    config.ui.transparent = true;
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
    app.t = T;

    // provider state as if everything had loaded
    {
        let p = &mut app.providers[0];
        p.auth = Some(AuthState::LoggedIn(demo::profile()));
        p.lists.insert(ListKey::Liked, Load::Ready(liked.clone()));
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
                app.theme = crate::theme::Theme::new(a, true);
            }
        }
        app.lyrics.insert(t.key(), Load::Ready(data::lyrics(&t.id)));
    }
    app.snap = snap.clone();
    app.pos = snap.position;
    demo::synth_spectrum(12.37, &mut app.spectrum);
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
            app.theme = crate::theme::Theme::new(crate::theme::ACCENT_DEFAULT, true);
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
    }
    app.focus = Pane::Main;

    let mut buf = Buffer::empty(Rect::new(0, 0, width, height));
    crate::ui::draw(&mut app, &mut buf);
    buf
}
