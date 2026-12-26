//! Application state and behaviour. Rendering lives in [`crate::ui`].
//!
//! Every provider call runs in a tokio task and reports back through an
//! [`AppEvent`]; the render loop never awaits the network.

use crate::art::{self, CoverStore};
use crate::icons::Icons;
use crate::term::TermCaps;
use crate::theme::{self, Palette, Rgb, Theme};
use navo_core::config::{ArtMode, Config, Density, IconSet, Language, UiTheme, VisualizerStyle};
use navo_core::{
    AuthState, Capabilities, LoginFlow, LoginPoll, Lyrics, MediaKey, NowPlaying, PlatformHooks, PlayReport,
    PlayState, PlaybackSource, PlayerControl, PlayerEvent, PlayerSnapshot, Playlist, Provider, ProviderKind,
    Queue, QueueOrigin, SearchResults, SetupField, Track, UserProfile, WaveFeedback,
};
use navo_core::{tr, trf};
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;
use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;

/// Number of spectrum bands we ask the player for.
pub const BANDS: usize = 64;
/// Length of the boot sequence.
pub const BOOT_SECS: f64 = 0.9;
/// Length of the title "decrypt" effect on track change.
pub const DECRYPT_SECS: f64 = 0.35;
/// Length of one header glitch.
pub const GLITCH_SECS: f64 = 0.12;

pub enum AppEvent {
    Term(Event),
    Player(PlayerEvent),
    Auth(usize, AuthState),
    List(usize, ListKey, Result<Vec<Track>, String>),
    Playlists(usize, Result<Vec<Playlist>, String>),
    Search(usize, String, Result<SearchResults, String>),
    Lyrics(String, Result<Option<Lyrics>, String>),
    Opened(u64, Result<PlaybackSource, String>),
    Wave(usize, bool, Result<Vec<Track>, String>),
    LoginFlow(usize, Result<LoginFlow, String>),
    LoginPoll(usize, Result<LoginPoll, String>),
    Setup(usize, Result<(), String>),
    LoggedOut(usize, Result<(), String>),
    /// A like toggle reached the service (provider, track, new state, result).
    Liked(usize, Track, bool, Result<(), String>),
    /// Background re-read of «Любимое» (provider, `liked_rev` at the start).
    LikedSync(usize, u64, Result<Vec<Track>, String>),
    /// A newer navo is out (its version).
    UpdateAvailable(String),
    Cover(String, Result<art::Cover, String>),
    Sixel(String, u16, u16, Option<ratatui_image::protocol::Protocol>),
    /// `config.toml` was written (or not) after a change on the settings screen.
    ConfigSaved(Result<(), String>),
}

/// Loadable value.
#[derive(Debug, Clone, Default)]
pub enum Load<T> {
    #[default]
    Idle,
    Loading,
    Ready(T),
    Failed(String),
}

impl<T> Load<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Load::Ready(t) => Some(t),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ListKey {
    Liked,
    Playlist(String),
    Album(String),
    Artist(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    Wave,
    Tracks(ListKey),
    Playlists,
    Queue,
    Lyrics,
    Search,
    Login,
    Settings,
}

/// A row of the settings screen, in navigation order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Language,
    Theme,
    DynamicTheme,
    Transparent,
    Animations,
    Boot,
    Density,
    Visualizer,
    Art,
    Icons,
}

impl Setting {
    pub const ALL: [Setting; 10] = [
        Setting::Language,
        Setting::Theme,
        Setting::DynamicTheme,
        Setting::Transparent,
        Setting::Animations,
        Setting::Boot,
        Setting::Density,
        Setting::Visualizer,
        Setting::Art,
        Setting::Icons,
    ];
    /// Row label.
    pub fn label(self) -> &'static str {
        match self {
            Setting::Language => tr!("язык интерфейса", "interface language", "interfeys tili"),
            Setting::Theme => tr!("тема", "theme", "mavzu"),
            Setting::DynamicTheme => tr!("акцент из обложки", "accent from cover", "muqovadan urğu"),
            Setting::Transparent => tr!("прозрачный фон", "transparent background", "şaffof fon"),
            Setting::Animations => tr!("анимации", "animations", "animatsiyalar"),
            Setting::Boot => tr!("заставка при запуске", "boot screen", "işga tuşiş ekrani"),
            Setting::Density => tr!("плотность", "density", "zichlik"),
            Setting::Visualizer => tr!("визуализатор", "visualizer", "vizualizator"),
            Setting::Art => tr!("обложки", "covers", "muqovalar"),
            Setting::Icons => tr!("иконки", "icons", "ikonkalar"),
        }
    }
    /// The `// section` the row belongs to (rows are listed in this order).
    pub fn group(self) -> &'static str {
        match self {
            // in all three languages, so the row is easy to find in any of them
            Setting::Language => "язык · language · til",
            Setting::Theme
            | Setting::DynamicTheme
            | Setting::Transparent
            | Setting::Animations
            | Setting::Boot => tr!("оформление", "appearance", "köriniş"),
            Setting::Density | Setting::Visualizer | Setting::Art | Setting::Icons => {
                tr!("списки и плеер", "lists and player", "röyxatlar va pleyer")
            }
        }
    }
}

fn on_off(v: bool) -> &'static str {
    if v { tr!("вкл", "on", "yoniq") } else { tr!("выкл", "off", "öçiq") }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Sidebar,
    Main,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideItem {
    Wave,
    Liked,
    Playlists,
    Playlist(usize),
    Queue,
    Lyrics,
    Settings,
}

/// Clickable regions recorded while drawing.
#[derive(Debug, Clone, PartialEq)]
pub enum Hit {
    Provider(usize),
    Side(usize),
    Row(usize),
    Progress,
    Prev,
    Toggle,
    Next,
    Shuffle,
    Repeat,
    Volume,
    Search,
    Help,
    Close,
    /// Scrollbar of the sidebar.
    SideScroll,
    /// A pack in the gallery of the settings screen.
    Pack(usize),
}

/// Selection + scroll of one list, with the eased highlight position.
#[derive(Debug, Clone, Default)]
pub struct ListState {
    pub sel: usize,
    pub offset: usize,
    from: f32,
    t0: f64,
}

impl ListState {
    pub const ANIM: f64 = 0.14;
    /// A settled state with `sel` selected.
    pub fn at(sel: usize) -> Self {
        Self { sel, offset: 0, from: sel as f32, t0: f64::NEG_INFINITY }
    }
    /// Visual (fractional) position of the highlight.
    pub fn visual(&self, now: f64) -> f32 {
        let p = ((now - self.t0) / Self::ANIM).clamp(0.0, 1.0);
        let e = theme::ease_out(p) as f32;
        self.from + (self.sel as f32 - self.from) * e
    }
    pub fn select(&mut self, idx: usize, now: f64) {
        if idx != self.sel {
            self.from = self.visual(now);
            self.t0 = now;
            self.sel = idx;
        }
    }
    /// Is the highlight still easing toward `sel`?
    pub fn animating(&self, now: f64) -> bool {
        now - self.t0 < Self::ANIM
    }
    /// Keep `sel` visible in a window of `height` rows (with a scroll margin).
    pub fn scroll_into_view(&mut self, height: usize, len: usize) {
        if height == 0 {
            return;
        }
        let margin = 2.min(height / 4);
        if self.sel < self.offset + margin {
            self.offset = self.sel.saturating_sub(margin);
        } else if self.sel + margin >= self.offset + height {
            self.offset = (self.sel + margin + 1).saturating_sub(height);
        }
        self.offset = self.offset.min(len.saturating_sub(height));
    }
    /// The selected item moved to index `n` because the list changed under
    /// it: follow it without animating or scrolling the view.
    fn follow(&mut self, n: usize) {
        let d = n as f32 - self.sel as f32;
        self.from += d;
        self.offset = (self.offset as f32 + d).max(0.0) as usize;
        self.sel = n;
    }
    /// Row `at` left a list that is now `len` long.
    fn row_removed(&mut self, at: usize, len: usize) {
        if at < self.sel {
            self.follow(self.sel - 1);
        }
        self.sel = self.sel.min(len.saturating_sub(1));
        self.from = self.from.min(self.sel as f32);
    }
}

/// How old the shown «Любимое» may get before opening it re-reads it from
/// the service (likes made in the phone app or on the web).
const LIKED_FRESH: f64 = 120.0;

pub enum LoginUi {
    None,
    Starting,
    Flow { flow: LoginFlow, started: f64, next_poll: f64 },
    Setup { fields: Vec<SetupField>, values: Vec<String>, focus: usize, message: String },
    Failed(String),
}

#[derive(Default)]
pub struct SearchState {
    pub query: String,
    pub editing: bool,
    pub results: Load<SearchResults>,
    /// Query the current results belong to.
    pub shown: String,
    pub due: Option<f64>,
}

/// A selectable row of the search view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchRow {
    Track(usize),
    Album(usize),
    Artist(usize),
    Playlist(usize),
}

pub struct Prov {
    pub p: Arc<dyn Provider>,
    pub kind: ProviderKind,
    pub caps: Capabilities,
    /// `None` until the first auth check returns.
    pub auth: Option<AuthState>,
    pub lists: HashMap<ListKey, Load<Arc<Vec<Track>>>>,
    pub titles: HashMap<ListKey, String>,
    pub playlists: Load<Vec<Playlist>>,
    pub search: SearchState,
    pub login: LoginUi,
    /// Bumped on every like toggle: a background re-read of «Любимое» that
    /// started before a toggle is stale and gets dropped.
    pub liked_rev: u64,
    /// Like toggles sent but not answered yet.
    pub likes_pending: usize,
    /// When «Любимое» was last read from the service (app time).
    pub liked_at: Option<f64>,
}

impl Prov {
    pub fn new(p: Arc<dyn Provider>) -> Self {
        Self {
            kind: p.kind(),
            caps: p.capabilities(),
            p,
            auth: None,
            lists: HashMap::new(),
            titles: HashMap::new(),
            playlists: Load::Idle,
            search: SearchState::default(),
            login: LoginUi::None,
            liked_rev: 0,
            likes_pending: 0,
            liked_at: None,
        }
    }
    pub fn profile(&self) -> Option<&UserProfile> {
        match &self.auth {
            Some(AuthState::LoggedIn(p)) => Some(p),
            _ => None,
        }
    }
    pub fn logged_in(&self) -> bool {
        self.profile().is_some()
    }
}

pub struct Status {
    pub text: String,
    pub error: bool,
    pub until: f64,
}

/// What actually renders covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtKind {
    Sixel,
    Blocks,
    Off,
}

pub struct App {
    pub providers: Vec<Prov>,
    pub active: usize,
    pub player: Arc<dyn PlayerControl>,
    pub platform: Arc<dyn PlatformHooks>,
    pub config: Config,
    pub http: Option<reqwest::Client>,
    pub tx: Option<UnboundedSender<AppEvent>>,

    pub view: View,
    /// Where `o` / Esc return to from the settings screen.
    settings_back: View,
    pub focus: Pane,
    pub side: ListState,
    pub lists: HashMap<String, ListState>,
    pub help: bool,
    pub fullscreen: bool,

    pub queue: Queue,
    pub now: Option<Track>,
    play_token: u64,
    pub opening: bool,
    pub snap: PlayerSnapshot,
    snap_pos: Duration,
    snap_t: f64,
    /// Interpolated position.
    pub pos: Duration,
    pub spectrum: Vec<f32>,
    raw_spectrum: Vec<f32>,
    pub viz: VisualizerStyle,
    pub art: ArtKind,
    pub picker: Option<ratatui_image::picker::Picker>,
    /// What the terminal can do (detected at start-up; defaults in snapshots).
    pub term: TermCaps,

    pub lyrics: HashMap<String, Load<Option<Arc<Lyrics>>>>,
    pub lyric_scroll: f32,
    pub covers: CoverStore,
    pub theme: Theme,
    pub icons: Icons,
    pub density: Density,
    pub status: Option<Status>,

    pub t: f64,
    pub hits: Vec<(Rect, Hit)>,
    /// Where the provider tabs end in the header (set while drawing).
    pub tabs_end: u16,
    pub quit: bool,
    /// Ask the terminal loop to clear & redraw (Sixel re-send).
    pub force_redraw: bool,

    /// Name of the audio output device (shown by the boot sequence).
    pub audio_device: Option<String>,
    /// Version of a newer navo release, once the start-up check found one.
    pub update_available: Option<String>,
    /// Start time of the boot sequence while it runs.
    pub boot: Option<f64>,
    boot_pending: bool,
    /// When the current track was opened (drives the title decrypt).
    pub decrypt_t0: f64,
    glitch_until: f64,
    next_glitch: f64,
    /// Slowly falling peak caps for the visualizer.
    pub peaks: Vec<f32>,
    /// Smoothed low-end level 0..=1 (progress head glow).
    pub level: f32,
    /// When the sidebar last got focus (drives its scanline sweep).
    pub side_focus_t0: f64,
    last_focus: Pane,

    listened: f64,
    last_platform: f64,
    last_state: PlayState,
    wave_loading: bool,
    /// Heights of list viewports measured during the last draw.
    pub page: usize,
}

impl App {
    pub fn new(
        providers: Vec<Arc<dyn Provider>>,
        player: Arc<dyn PlayerControl>,
        platform: Arc<dyn PlatformHooks>,
        config: Config,
        http: Option<reqwest::Client>,
        tx: Option<UnboundedSender<AppEvent>>,
    ) -> Self {
        let providers: Vec<Prov> = providers.into_iter().map(Prov::new).collect();
        let active =
            config.default_provider.and_then(|k| providers.iter().position(|p| p.kind == k)).unwrap_or(0);
        let pal = Palette::for_theme(config.ui.theme);
        let accent = config.ui.accent.as_deref().and_then(Rgb::parse).unwrap_or(pal.accent);
        let theme = Theme::with_palette(pal, accent, config.ui.transparent, config.ui.animations);
        let boot_pending = config.ui.boot && pal.is_neon() && config.ui.animations;
        let art = match config.ui.art {
            ArtMode::Off => ArtKind::Off,
            ArtMode::Blocks => ArtKind::Blocks,
            ArtMode::Sixel => ArtKind::Sixel,
            ArtMode::Auto => {
                if auto_images() {
                    ArtKind::Sixel
                } else {
                    ArtKind::Blocks
                }
            }
        };
        let mut queue = Queue::new();
        queue.set_repeat(navo_core::RepeatMode::Off);
        Self {
            providers,
            active,
            player,
            platform,
            icons: Icons::for_set(config.ui.icons),
            viz: config.ui.visualizer,
            density: config.ui.density,
            term: TermCaps::default(),
            config,
            http,
            tx,
            view: View::Tracks(ListKey::Liked),
            settings_back: View::Tracks(ListKey::Liked),
            focus: Pane::Main,
            side: ListState { sel: 1, from: 1.0, ..Default::default() },
            lists: HashMap::new(),
            help: false,
            fullscreen: false,
            queue,
            now: None,
            play_token: 0,
            opening: false,
            snap: PlayerSnapshot::default(),
            snap_pos: Duration::ZERO,
            snap_t: 0.0,
            pos: Duration::ZERO,
            spectrum: vec![0.0; BANDS],
            raw_spectrum: vec![0.0; BANDS],
            art,
            picker: None,
            lyrics: HashMap::new(),
            lyric_scroll: 0.0,
            covers: CoverStore::default(),
            theme,
            status: None,
            t: 0.0,
            hits: Vec::new(),
            tabs_end: 0,
            quit: false,
            force_redraw: false,
            audio_device: None,
            update_available: None,
            boot: None,
            boot_pending,
            decrypt_t0: f64::NEG_INFINITY,
            glitch_until: f64::NEG_INFINITY,
            next_glitch: 12.0,
            peaks: vec![0.0; BANDS],
            level: 0.0,
            side_focus_t0: f64::NEG_INFINITY,
            last_focus: Pane::Main,
            listened: 0.0,
            last_platform: 0.0,
            last_state: PlayState::Stopped,
            wave_loading: false,
            page: 10,
        }
    }

    // ------------------------------------------------------------ helpers

    pub fn prov(&self) -> &Prov {
        &self.providers[self.active]
    }
    fn prov_index(&self, kind: ProviderKind) -> Option<usize> {
        self.providers.iter().position(|p| p.kind == kind)
    }

    fn spawn<F>(&self, fut: F)
    where
        F: Future<Output = AppEvent> + Send + 'static,
    {
        if let Some(tx) = self.tx.clone() {
            tokio::spawn(async move {
                let ev = fut.await;
                let _ = tx.send(ev);
            });
        }
    }

    pub fn info(&mut self, text: impl Into<String>) {
        self.status = Some(Status { text: text.into(), error: false, until: self.t + 3.5 });
    }
    pub fn error(&mut self, text: impl Into<String>) {
        let text = text.into();
        tracing::warn!(%text, "ui error");
        self.status = Some(Status { text, error: true, until: self.t + 6.0 });
    }

    pub fn list_key(&self) -> String {
        let p = self.prov().kind.id();
        match &self.view {
            View::Wave => format!("{p}/wave"),
            View::Tracks(ListKey::Liked) => format!("{p}/liked"),
            View::Tracks(ListKey::Playlist(id)) => format!("{p}/pl/{id}"),
            View::Tracks(ListKey::Album(id)) => format!("{p}/al/{id}"),
            View::Tracks(ListKey::Artist(id)) => format!("{p}/ar/{id}"),
            View::Playlists => format!("{p}/playlists"),
            View::Queue => "queue".into(),
            View::Lyrics => "lyrics".into(),
            View::Search => format!("{p}/search"),
            View::Login => "login".into(),
            View::Settings => "settings".into(),
        }
    }
    pub fn list_state(&self) -> ListState {
        self.lists.get(&self.list_key()).cloned().unwrap_or_default()
    }
    pub fn list_state_mut(&mut self) -> &mut ListState {
        let k = self.list_key();
        self.lists.entry(k).or_default()
    }

    /// Tracks shown by a track-list view.
    pub fn view_tracks(&self) -> Option<&Vec<Track>> {
        match &self.view {
            View::Tracks(k) => self.prov().lists.get(k).and_then(|l| l.ready()).map(|t| &**t),
            _ => None,
        }
    }

    pub fn search_rows(&self) -> Vec<SearchRow> {
        let Some(r) = self.prov().search.results.ready() else { return Vec::new() };
        let mut rows = Vec::new();
        rows.extend((0..r.tracks.len().min(8)).map(SearchRow::Track));
        rows.extend((0..r.albums.len().min(4)).map(SearchRow::Album));
        rows.extend((0..r.artists.len().min(4)).map(SearchRow::Artist));
        rows.extend((0..r.playlists.len().min(4)).map(SearchRow::Playlist));
        rows
    }

    pub fn sidebar_items(&self) -> Vec<SideItem> {
        let caps = self.prov().caps;
        let mut v = Vec::new();
        if caps.wave {
            v.push(SideItem::Wave);
        }
        v.push(SideItem::Liked);
        v.push(SideItem::Playlists);
        if let Some(pls) = self.prov().playlists.ready() {
            v.extend((0..pls.len().min(8)).map(SideItem::Playlist));
        }
        v.push(SideItem::Queue);
        v.push(SideItem::Lyrics);
        v.push(SideItem::Settings);
        v
    }

    /// Length of the list in the main pane (for navigation).
    pub fn main_len(&self) -> usize {
        match &self.view {
            View::Tracks(_) => self.view_tracks().map_or(0, Vec::len),
            View::Playlists => self.prov().playlists.ready().map_or(0, Vec::len),
            View::Queue => self.queue.len(),
            View::Search => self.search_rows().len(),
            View::Wave => self.queue_if_wave().map_or(0, |q| q.len()),
            View::Settings => Setting::ALL.len(),
            View::Lyrics | View::Login => 0,
        }
    }

    fn queue_if_wave(&self) -> Option<&Queue> {
        (self.queue.is_wave() && self.queue.tracks().first().is_some_and(|t| t.provider == self.prov().kind))
            .then_some(&self.queue)
    }

    pub fn current_lyrics(&self) -> Option<&Load<Option<Arc<Lyrics>>>> {
        self.now.as_ref().and_then(|t| self.lyrics.get(&t.key()))
    }

    /// Duration of the current track (player first, metadata second).
    pub fn duration(&self) -> Duration {
        self.snap.duration.or_else(|| self.now.as_ref().map(Track::duration)).unwrap_or_default()
    }

    pub fn is_playing(&self) -> bool {
        self.snap.state == PlayState::Playing
    }

    /// Text icons (`ui.icons = "ascii" | "nerd"`) instead of sprites.
    pub fn text_icons(&self) -> bool {
        self.config.ui.icons != IconSet::Unicode
    }

    /// Two-line rows with thumbnails?
    pub fn comfortable(&self) -> bool {
        self.density == Density::Comfortable
    }

    /// Progress of the boot sequence (0..1) while it runs.
    pub fn boot_progress(&self) -> Option<f64> {
        let start = self.boot?;
        let p = (self.t - start) / BOOT_SECS;
        (p < 1.0).then_some(p.max(0.0))
    }

    /// Progress of the title decrypt (0..1), 1 when settled or motion is off.
    pub fn decrypt_progress(&self) -> f32 {
        if !self.theme.fx() {
            return 1.0;
        }
        ((self.t - self.decrypt_t0) / DECRYPT_SECS).clamp(0.0, 1.0) as f32
    }

    /// Phase (0..1) of the header glitch while one is running.
    pub fn glitch_phase(&self) -> Option<f32> {
        if !self.theme.fx() || self.t >= self.glitch_until {
            return None;
        }
        Some((1.0 - (self.glitch_until - self.t) / GLITCH_SECS).clamp(0.0, 1.0) as f32)
    }

    /// Progress (0..1) of the sidebar's focus sweep while it runs.
    pub fn side_sweep(&self) -> Option<f32> {
        if !self.theme.fx() {
            return None;
        }
        let p = (self.t - self.side_focus_t0) / crate::ui::SIDE_SWEEP_SECS;
        (0.0..1.0).contains(&p).then_some(p as f32)
    }

    /// Is anything moving on screen? Drives the adaptive frame rate.
    pub fn animating(&self) -> bool {
        if self.boot.is_some() || self.is_playing() || self.opening || self.force_redraw {
            return true;
        }
        if self.decrypt_progress() < 1.0 || self.glitch_phase().is_some() || self.side_sweep().is_some() {
            return true;
        }
        if self.theme.target() != self.theme.accent || self.side.animating(self.t) {
            return true;
        }
        if self.lists.get(&self.list_key()).is_some_and(|l| l.animating(self.t)) {
            return true;
        }
        // spinners and skeletons
        let prov = self.prov();
        let loading = match &self.view {
            View::Tracks(k) => matches!(prov.lists.get(k), Some(Load::Loading) | None),
            View::Playlists => matches!(prov.playlists, Load::Loading),
            View::Search => matches!(prov.search.results, Load::Loading) || prov.search.due.is_some(),
            View::Login => !matches!(prov.login, LoginUi::None | LoginUi::Failed(_)) || prov.auth.is_none(),
            View::Lyrics => matches!(self.current_lyrics(), Some(Load::Loading)),
            _ => false,
        };
        loading || self.wave_loading || self.peaks.iter().any(|p| *p > 0.02)
    }

    /// Skip the boot sequence.
    pub fn skip_boot(&mut self) {
        if self.boot.take().is_some() {
            self.force_redraw = true;
        }
    }

    // ------------------------------------------------------------ start-up

    /// Kick off the initial auth checks.
    pub fn start(&mut self) {
        for i in 0..self.providers.len() {
            self.check_auth(i);
        }
    }

    fn check_auth(&self, i: usize) {
        let p = self.providers[i].p.clone();
        self.spawn(async move { AppEvent::Auth(i, p.auth_state().await) });
    }

    fn after_login(&mut self, i: usize) {
        self.request_list(i, ListKey::Liked, false);
        self.request_playlists(i);
        if i == self.active && self.view == View::Login {
            self.view = View::Tracks(ListKey::Liked);
            self.side.select(self.side_index(SideItem::Liked), self.t);
        }
    }

    fn request_list(&mut self, i: usize, key: ListKey, force: bool) {
        let prov = &mut self.providers[i];
        if !force && matches!(prov.lists.get(&key), Some(Load::Ready(_) | Load::Loading)) {
            return;
        }
        prov.lists.insert(key.clone(), Load::Loading);
        let p = prov.p.clone();
        let playlist = match &key {
            ListKey::Playlist(id) => {
                prov.playlists.ready().and_then(|v| v.iter().find(|pl| &pl.id == id).cloned())
            }
            _ => None,
        };
        self.spawn(async move {
            let r = match &key {
                ListKey::Liked => p.liked_tracks().await,
                ListKey::Playlist(_) => match playlist {
                    Some(pl) => p.playlist_tracks(&pl).await,
                    None => Err(navo_core::Error::NotFound),
                },
                ListKey::Album(id) => p.album_tracks(id).await,
                ListKey::Artist(id) => p.artist_tracks(id).await,
            };
            AppEvent::List(i, key, r.map_err(|e| e.to_string()))
        });
    }

    fn request_playlists(&mut self, i: usize) {
        let prov = &mut self.providers[i];
        if matches!(prov.playlists, Load::Loading) {
            return;
        }
        prov.playlists = Load::Loading;
        let p = prov.p.clone();
        self.spawn(async move { AppEvent::Playlists(i, p.playlists().await.map_err(|e| e.to_string())) });
    }

    fn request_lyrics(&mut self, track: &Track) {
        let key = track.key();
        if self.lyrics.contains_key(&key) {
            return;
        }
        if !track.has_lyrics {
            self.lyrics.insert(key, Load::Ready(None));
            return;
        }
        let Some(i) = self.prov_index(track.provider) else { return };
        self.lyrics.insert(key.clone(), Load::Loading);
        let p = self.providers[i].p.clone();
        let t = track.clone();
        self.spawn(async move { AppEvent::Lyrics(key, p.lyrics(&t).await.map_err(|e| e.to_string())) });
    }

    pub fn request_cover(&mut self, url: &str) {
        if !self.covers.want(url) {
            return;
        }
        if self.tx.is_none() {
            // snapshot mode: decode demo art synchronously
            let res = art::demo_cover(url).ok_or_else(|| "no cover".to_string());
            self.covers.insert(url.to_string(), res);
            return;
        }
        let http = self.http.clone().unwrap_or_default();
        let u = url.to_string();
        self.spawn(async move { AppEvent::Cover(u.clone(), art::load(u, http).await) });
    }

    /// Start a Sixel encode for `url` at `w`×`h` cells, if needed. Runs on
    /// the blocking pool; the result arrives as [`AppEvent::Sixel`] and the
    /// image is drawn from the next frame on (half blocks until then).
    pub fn request_sixel(&mut self, url: &str, w: u16, h: u16) {
        let (Some(picker), Some(cover)) = (self.picker.clone(), self.covers.ready(url)) else { return };
        if !self.covers.sixel_begin(url, w, h) {
            return;
        }
        let u = url.to_string();
        if self.tx.is_none() {
            // snapshot / test mode: encode right away
            let p = art::encode_sixel(&picker, &cover, w, h);
            self.covers.sixel_done(u, w, h, p);
            return;
        }
        self.spawn(async move {
            let p = tokio::task::spawn_blocking(move || art::encode_sixel(&picker, &cover, w, h))
                .await
                .ok()
                .flatten();
            AppEvent::Sixel(u, w, h, p)
        });
    }

    // ------------------------------------------------------------ playback

    /// Replace the queue and start playing `idx`.
    pub fn play_tracks(&mut self, tracks: Vec<Track>, idx: usize, origin: QueueOrigin) {
        if tracks.is_empty() {
            return;
        }
        self.finish_current(false);
        self.queue.replace(tracks, idx, origin);
        self.open_current(true);
    }

    fn open_current(&mut self, autoplay: bool) {
        let Some(track) = self.queue.current().cloned() else {
            self.now = None;
            self.player.stop();
            return;
        };
        self.play_token += 1;
        let token = self.play_token;
        self.listened = 0.0;
        self.opening = true;
        self.decrypt_t0 = self.t;
        self.pos = Duration::ZERO;
        self.snap_pos = Duration::ZERO;
        if let Some(url) = &track.cover_url {
            let u = url.clone();
            self.request_cover(&u);
            self.apply_cover_accent(&u);
        } else {
            self.reset_accent();
        }
        self.request_lyrics(&track);
        self.now = Some(track.clone());
        let Some(i) = self.prov_index(track.provider) else {
            self.error(tr!(
                "провайдер трека недоступен",
                "the track's service is unavailable",
                "trek servisi mavjud emas"
            ));
            return;
        };
        let p = self.providers[i].p.clone();
        let quality = self.config.quality;
        let _ = autoplay;
        self.spawn(async move {
            AppEvent::Opened(token, p.open(&track, quality).await.map_err(|e| e.to_string()))
        });
    }

    fn apply_cover_accent(&mut self, url: &str) {
        if !self.config.ui.dynamic_theme {
            return;
        }
        if let Some(c) = self.covers.ready(url) {
            match c.accent {
                Some(a) => {
                    let a = self.theme.pal.adapt_accent(a);
                    self.theme.set_accent(a, self.t)
                }
                None => self.reset_accent(),
            }
        }
    }

    fn reset_accent(&mut self) {
        let base = self.config.ui.accent.as_deref().and_then(Rgb::parse).unwrap_or(self.theme.pal.accent);
        self.theme.set_accent(base, self.t);
    }

    /// Report the track that is being left (ended or skipped).
    fn finish_current(&mut self, finished: bool) {
        let Some(track) = self.now.clone() else { return };
        let played = Duration::from_secs_f64(self.listened.max(0.0));
        let Some(i) = self.prov_index(track.provider) else { return };
        let p = self.providers[i].p.clone();
        let from_wave = self.queue.is_wave();
        let position = self.pos;
        if played >= Duration::from_secs(30) || finished {
            let report = PlayReport { track: track.clone(), played, position, finished, from_wave };
            let p2 = p.clone();
            if let Some(tx) = &self.tx {
                let _ = tx;
                tokio::spawn(async move {
                    if let Err(e) = p2.report_play(report).await {
                        tracing::debug!(error = %e, "report_play failed");
                    }
                });
            }
        }
        if from_wave {
            let fb = if finished {
                WaveFeedback::Finished { track, played }
            } else {
                WaveFeedback::Skipped { track, played }
            };
            self.feedback(p, fb);
        }
    }

    fn feedback(&self, p: Arc<dyn Provider>, fb: WaveFeedback) {
        if self.tx.is_some() {
            tokio::spawn(async move {
                if let Err(e) = p.wave_feedback(fb).await {
                    tracing::debug!(error = %e, "wave_feedback failed");
                }
            });
        }
    }

    pub fn next(&mut self) {
        if self.now.is_none() {
            return;
        }
        self.finish_current(false);
        if self.queue.next().is_some() {
            self.open_current(true);
        } else {
            self.info(tr!("Очередь закончилась", "Queue finished", "Navbat tugadi"));
        }
    }

    pub fn prev(&mut self) {
        if self.pos > Duration::from_secs(4) {
            self.seek_to(Duration::ZERO);
            return;
        }
        if self.now.is_none() {
            return;
        }
        self.finish_current(false);
        self.queue.prev();
        self.open_current(true);
    }

    pub fn toggle(&mut self) {
        if self.now.is_none() {
            // nothing loaded: play the selected list
            self.activate();
            return;
        }
        self.player.toggle();
    }

    pub fn seek_to(&mut self, pos: Duration) {
        let pos = pos.min(self.duration());
        self.player.seek(pos);
        self.pos = pos;
        self.snap_pos = pos;
        self.snap_t = self.t;
        self.last_platform = 0.0;
    }

    fn seek_by(&mut self, secs: i64) {
        let cur = self.pos.as_secs_f64();
        let target = (cur + secs as f64).max(0.0);
        self.seek_to(Duration::from_secs_f64(target));
    }

    fn volume_by(&mut self, d: f32) {
        let v = ((self.snap.volume + d) * 20.0).round() / 20.0;
        let v = v.clamp(0.0, 1.0);
        self.player.set_volume(v);
        self.snap.volume = v;
        self.config.volume = v;
    }

    fn toggle_like(&mut self) {
        // liked target: the selected track in a list, else the playing one
        let track = self.selected_track().or_else(|| self.now.clone());
        let Some(track) = track else { return };
        let Some(i) = self.prov_index(track.provider) else { return };
        if !self.providers[i].caps.likes {
            self.info(tr!(
                "Лайки не поддерживаются",
                "Likes are not supported",
                "Yoqtirişlar qöllab-quvvatlanmaydi"
            ));
            return;
        }
        let new = !track.liked.unwrap_or(false);
        self.set_liked_local(&track.key(), new);
        self.sync_liked(i, &track, new);
        let prov = &mut self.providers[i];
        prov.liked_rev += 1;
        prov.likes_pending += 1;
        let p = prov.p.clone();
        if new && self.queue.is_wave() {
            self.feedback(p.clone(), WaveFeedback::Liked { track: track.clone() });
        }
        self.spawn(async move {
            let r = p.set_liked(&track, new).await.map_err(|e| e.to_string());
            AppEvent::Liked(i, track, new, r)
        });
        self.info(if new {
            tr!("Добавлено в «Любимое»", "Added to Liked", "«Sevimlilar»ga qöşildi")
        } else {
            tr!("Убрано из «Любимого»", "Removed from Liked", "«Sevimlilar»dan olib taşlandi")
        });
    }

    fn set_liked_local(&mut self, key: &str, liked: bool) {
        let fix = |t: &mut Track| {
            if t.key() == key {
                t.liked = Some(liked);
            }
        };
        for p in &mut self.providers {
            for l in p.lists.values_mut() {
                if let Load::Ready(v) = l
                    && v.iter().any(|t| t.key() == key)
                {
                    // copy-on-write: lists are shared with the renderer
                    Arc::make_mut(v).iter_mut().for_each(fix);
                }
            }
        }
        self.queue.tracks_mut().iter_mut().for_each(fix);
        if let Some(t) = &mut self.now {
            fix(t);
        }
    }

    /// Selection key of provider `i`'s «Любимое» (see [`App::list_key`]).
    fn liked_sel_key(&self, i: usize) -> String {
        format!("{}/liked", self.providers[i].kind.id())
    }

    fn liked_on_screen(&self, i: usize) -> bool {
        i == self.active && self.view == View::Tracks(ListKey::Liked)
    }

    /// Keep provider `i`'s «Любимое» in step with a like toggle. A new like
    /// goes on top, newest first as the services list them, and gets the
    /// highlight. An unlike takes the track out, except while that list is
    /// on screen: there the row stays (struck out) so the cursor does not
    /// jump and a second `l` undoes it; [`App::prune_liked`] drops it later.
    fn sync_liked(&mut self, i: usize, track: &Track, liked: bool) {
        let key = track.key();
        let on_screen = self.liked_on_screen(i);
        let sel_key = self.liked_sel_key(i);
        let Some(Load::Ready(v)) = self.providers[i].lists.get_mut(&ListKey::Liked) else { return };
        match (liked, v.iter().position(|t| t.key() == key)) {
            (true, None) => {
                let mut t = track.clone();
                t.liked = Some(true);
                Arc::make_mut(v).insert(0, t);
                self.lists.insert(sel_key, ListState::at(0));
            }
            (false, Some(n)) if !on_screen => {
                let list = Arc::make_mut(v);
                list.remove(n);
                let len = list.len();
                if let Some(ls) = self.lists.get_mut(&sel_key) {
                    ls.row_removed(n, len);
                }
            }
            _ => {}
        }
    }

    /// Drop the rows unliked while «Любимое» was on screen.
    fn prune_liked(&mut self, i: usize) {
        let sel_key = self.liked_sel_key(i);
        let Some(Load::Ready(v)) = self.providers[i].lists.get_mut(&ListKey::Liked) else { return };
        if v.iter().all(|t| t.liked != Some(false)) {
            return;
        }
        let list = Arc::make_mut(v);
        let ls = self.lists.entry(sel_key).or_default();
        for n in (0..list.len()).rev() {
            if list[n].liked == Some(false) {
                list.remove(n);
                ls.row_removed(n, list.len());
            }
        }
    }

    /// Re-read «Любимое» in the background when the shown copy is older than
    /// [`LIKED_FRESH`], keeping it on screen meanwhile, so likes made in the
    /// phone app or on the web show up without a restart.
    fn refresh_liked(&mut self, i: usize) {
        let t = self.t;
        let prov = &mut self.providers[i];
        let fresh = prov.liked_at.is_some_and(|at| t - at < LIKED_FRESH);
        if fresh || prov.likes_pending > 0 || !matches!(prov.lists.get(&ListKey::Liked), Some(Load::Ready(_)))
        {
            return;
        }
        prov.liked_at = Some(t);
        let rev = prov.liked_rev;
        let p = prov.p.clone();
        self.spawn(
            async move { AppEvent::LikedSync(i, rev, p.liked_tracks().await.map_err(|e| e.to_string())) },
        );
    }

    /// Swap in a re-read «Любимое», keeping the highlight on the same track.
    fn replace_liked(&mut self, i: usize, fresh: Vec<Track>) {
        let sel_key = self.liked_sel_key(i);
        let prov = &mut self.providers[i];
        if let (Some(Load::Ready(old)), Some(ls)) =
            (prov.lists.get(&ListKey::Liked), self.lists.get_mut(&sel_key))
        {
            let cur = old.get(ls.sel).map(Track::key);
            match cur.and_then(|k| fresh.iter().position(|t| t.key() == k)) {
                Some(n) => ls.follow(n),
                None => ls.row_removed(usize::MAX, fresh.len()),
            }
        }
        prov.lists.insert(ListKey::Liked, Load::Ready(Arc::new(fresh)));
    }

    pub fn start_wave(&mut self) {
        let i = self.active;
        if !self.providers[i].caps.wave {
            return;
        }
        if self.queue_if_wave().is_some() {
            // already running: just play/pause
            self.player.toggle();
            return;
        }
        self.wave_loading = true;
        let p = self.providers[i].p.clone();
        self.spawn(async move { AppEvent::Wave(i, true, p.wave_start().await.map_err(|e| e.to_string())) });
    }

    pub fn selected_track(&self) -> Option<Track> {
        let ls = self.list_state();
        match &self.view {
            View::Tracks(_) => self.view_tracks()?.get(ls.sel).cloned(),
            View::Queue | View::Wave => self.queue.tracks().get(ls.sel).cloned(),
            View::Search => match self.search_rows().get(ls.sel)? {
                SearchRow::Track(i) => self.prov().search.results.ready()?.tracks.get(*i).cloned(),
                _ => None,
            },
            _ => None,
        }
    }

    /// Enter in the main pane.
    pub fn activate(&mut self) {
        let sel = self.list_state().sel;
        match self.view.clone() {
            View::Tracks(key) => {
                if let Some(tracks) = self.view_tracks().cloned() {
                    let title = self.prov().titles.get(&key).cloned().unwrap_or_default();
                    let origin = match key {
                        ListKey::Liked => QueueOrigin::Liked,
                        ListKey::Playlist(_) => QueueOrigin::Playlist(title),
                        ListKey::Album(_) => QueueOrigin::Album(title),
                        ListKey::Artist(_) => QueueOrigin::Artist(title),
                    };
                    self.play_tracks(tracks, sel, origin);
                }
            }
            View::Playlists => {
                if let Some(pl) = self.prov().playlists.ready().and_then(|v| v.get(sel).cloned()) {
                    self.open_playlist(&pl);
                }
            }
            View::Queue | View::Wave => {
                if self.view == View::Wave && self.queue_if_wave().is_none() {
                    self.start_wave();
                    return;
                }
                if sel < self.queue.len() {
                    self.finish_current(false);
                    self.queue.jump_to(sel);
                    self.open_current(true);
                }
            }
            View::Search => self.activate_search(sel),
            View::Settings => self.change_setting(1),
            View::Lyrics => {}
            View::Login => self.begin_login(),
        }
    }

    fn activate_search(&mut self, sel: usize) {
        let Some(row) = self.search_rows().get(sel).copied() else { return };
        let Some(r) = self.prov().search.results.ready().cloned() else { return };
        match row {
            SearchRow::Track(i) => {
                let q = self.prov().search.shown.clone();
                self.play_tracks(r.tracks.clone(), i, QueueOrigin::Search(q));
            }
            SearchRow::Album(i) => {
                if let Some(a) = r.albums.get(i) {
                    let k = ListKey::Album(a.id.clone());
                    self.open_list(k, a.title.clone());
                }
            }
            SearchRow::Artist(i) => {
                if let Some(a) = r.artists.get(i) {
                    let k = ListKey::Artist(a.id.clone());
                    self.open_list(k, a.name.clone());
                }
            }
            SearchRow::Playlist(i) => {
                if let Some(p) = r.playlists.get(i) {
                    self.open_playlist(p);
                }
            }
        }
    }

    fn open_playlist(&mut self, pl: &Playlist) {
        let i = self.active;
        // make sure request_list can find the playlist object
        if let Load::Ready(v) = &mut self.providers[i].playlists {
            if !v.iter().any(|p| p.id == pl.id) {
                v.push(pl.clone());
            }
        } else {
            self.providers[i].playlists = Load::Ready(vec![pl.clone()]);
        }
        self.open_list(ListKey::Playlist(pl.id.clone()), pl.title.clone());
    }

    fn open_list(&mut self, key: ListKey, title: String) {
        let i = self.active;
        self.providers[i].titles.insert(key.clone(), title);
        self.request_list(i, key.clone(), false);
        self.view = View::Tracks(key);
        self.focus = Pane::Main;
    }

    // ------------------------------------------------------------ navigation

    pub fn side_index(&self, item: SideItem) -> usize {
        self.sidebar_items().iter().position(|i| *i == item).unwrap_or(0)
    }

    fn open_side(&mut self, item: SideItem) {
        let i = self.active;
        let idx = self.side_index(item);
        self.side.select(idx, self.t);
        if !self.providers[i].logged_in()
            && !matches!(item, SideItem::Queue | SideItem::Lyrics | SideItem::Settings)
        {
            self.view = View::Login;
            return;
        }
        match item {
            SideItem::Wave => self.view = View::Wave,
            SideItem::Liked => {
                self.providers[i].titles.insert(ListKey::Liked, tr!("Любимое", "Liked", "Sevimlilar").into());
                self.prune_liked(i);
                self.request_list(i, ListKey::Liked, false);
                self.refresh_liked(i);
                self.view = View::Tracks(ListKey::Liked);
            }
            SideItem::Playlists => {
                if !matches!(self.providers[i].playlists, Load::Ready(_)) {
                    self.request_playlists(i);
                }
                self.view = View::Playlists;
            }
            SideItem::Playlist(n) => {
                if let Some(pl) = self.providers[i].playlists.ready().and_then(|v| v.get(n).cloned()) {
                    self.open_list(ListKey::Playlist(pl.id.clone()), pl.title.clone());
                    self.focus = Pane::Sidebar;
                }
            }
            SideItem::Queue => {
                self.view = View::Queue;
                if let Some(c) = self.queue.current_index() {
                    let t = self.t;
                    self.list_state_mut().select(c, t);
                }
            }
            SideItem::Lyrics => self.view = View::Lyrics,
            SideItem::Settings => self.open_settings(),
        }
    }

    // ------------------------------------------------------------ settings

    /// Show the settings screen (`o`, the sidebar entry).
    pub fn open_settings(&mut self) {
        if self.view != View::Settings {
            self.settings_back = self.view.clone();
            self.view = View::Settings;
        }
        self.fullscreen = false;
        self.side.select(self.side_index(SideItem::Settings), self.t);
    }

    /// Leave the settings screen for the view it was opened from.
    pub fn close_settings(&mut self) {
        if self.view != View::Settings {
            return;
        }
        let back = std::mem::replace(&mut self.settings_back, View::Tracks(ListKey::Liked));
        let logged = self.prov().logged_in();
        self.view = match back {
            View::Settings => View::Tracks(ListKey::Liked),
            View::Login if logged => View::Tracks(ListKey::Liked),
            v if !logged && !matches!(v, View::Queue | View::Lyrics) => View::Login,
            v => v,
        };
        let item = match &self.view {
            View::Wave => Some(SideItem::Wave),
            View::Tracks(ListKey::Liked) | View::Login => Some(SideItem::Liked),
            View::Playlists => Some(SideItem::Playlists),
            View::Queue => Some(SideItem::Queue),
            View::Lyrics => Some(SideItem::Lyrics),
            _ => None,
        };
        if let Some(it) = item {
            self.side.select(self.side_index(it), self.t);
        }
    }

    /// The row the cursor is on.
    pub fn current_setting(&self) -> Setting {
        Setting::ALL[self.list_state().sel.min(Setting::ALL.len() - 1)]
    }

    /// The value of a row as the settings screen shows it, plus a note when
    /// the row does not apply in the current pack.
    pub fn setting_value(&self, s: Setting) -> (String, Option<&'static str>) {
        let ui = &self.config.ui;
        let pal = self.theme.pal;
        match s {
            Setting::Language => (self.config.language.native_name().into(), None),
            Setting::Theme => (pal.title().to_string(), None),
            Setting::DynamicTheme => (on_off(ui.dynamic_theme).into(), None),
            Setting::Transparent if pal.light => (
                "—".into(),
                Some(tr!(
                    "на светлой теме фон всегда сплошной",
                    "light themes always paint a solid background",
                    "oçiq mavzularda fon doim yaxlit"
                )),
            ),
            Setting::Transparent => (on_off(ui.transparent).into(), None),
            Setting::Animations => (on_off(ui.animations).into(), None),
            Setting::Boot if !pal.is_neon() => (
                "—".into(),
                Some(tr!(
                    "только в тёмных HUD-темах",
                    "dark HUD themes only",
                    "faqat qoronği HUD mavzularida"
                )),
            ),
            Setting::Boot => (on_off(ui.boot).into(), None),
            Setting::Density => (
                match self.density {
                    Density::Comfortable => tr!("с обложками", "with covers", "muqovali"),
                    Density::Compact => tr!("компактный", "compact", "ixçam"),
                }
                .into(),
                None,
            ),
            Setting::Visualizer => (
                match self.viz {
                    VisualizerStyle::Bars => tr!("столбцы", "bars", "ustunlar"),
                    VisualizerStyle::Mirror => tr!("зеркало", "mirror", "közgu"),
                    VisualizerStyle::Wave => tr!("волна", "wave", "tölqin"),
                    VisualizerStyle::Off => tr!("выключен", "off", "öçiq"),
                }
                .into(),
                None,
            ),
            Setting::Art => {
                let (v, want_sixel) = match ui.art {
                    ArtMode::Auto => (tr!("авто", "auto", "avto"), true),
                    ArtMode::Sixel => ("sixel", true),
                    ArtMode::Blocks => (tr!("блоки", "blocks", "bloklar"), false),
                    ArtMode::Off => (tr!("выключены", "off", "öçiq"), false),
                };
                let note = (want_sixel && self.art == ArtKind::Blocks && self.tx.is_some())
                    .then_some(image_restart_note());
                (v.into(), note)
            }
            Setting::Icons => (
                match ui.icons {
                    IconSet::Unicode => "unicode",
                    IconSet::Nerd => "nerd font",
                    IconSet::Ascii => "ascii",
                }
                .into(),
                None,
            ),
        }
    }

    /// Is the row editable in the current pack?
    pub fn setting_enabled(&self, s: Setting) -> bool {
        let pal = self.theme.pal;
        match s {
            Setting::Transparent => !pal.light,
            Setting::Boot => pal.is_neon(),
            _ => true,
        }
    }

    /// Step the row under the cursor by `dir` (+1 / −1) and save.
    pub fn change_setting(&mut self, dir: i32) {
        let s = self.current_setting();
        if !self.setting_enabled(s) {
            return;
        }
        let ui = &self.config.ui;
        match s {
            Setting::Language => {
                let n = Language::ALL.len() as i32;
                let i = Language::ALL.iter().position(|l| *l == self.config.language).unwrap_or(0) as i32;
                self.set_language(Language::ALL[((i + dir).rem_euclid(n)) as usize]);
            }
            Setting::Theme => {
                let n = UiTheme::ALL.len() as i32;
                let i = UiTheme::ALL.iter().position(|t| *t == ui.theme).unwrap_or(0) as i32;
                self.set_theme(UiTheme::ALL[((i + dir).rem_euclid(n)) as usize]);
            }
            Setting::DynamicTheme => self.set_dynamic_theme(!ui.dynamic_theme),
            Setting::Transparent => self.set_transparent(!ui.transparent),
            Setting::Animations => self.set_animations(!ui.animations),
            Setting::Boot => {
                self.config.ui.boot = !ui.boot;
                self.info(if self.config.ui.boot {
                    tr!("Заставка при запуске включена", "Boot screen on", "Işga tuşiş ekrani yoqildi")
                } else {
                    tr!("Заставка при запуске выключена", "Boot screen off", "Işga tuşiş ekrani öçirildi")
                });
            }
            Setting::Density => self.toggle_density(),
            Setting::Visualizer => self.cycle_visualizer(dir),
            Setting::Art => {
                const MODES: [ArtMode; 4] = [ArtMode::Auto, ArtMode::Sixel, ArtMode::Blocks, ArtMode::Off];
                let i = MODES.iter().position(|m| *m == ui.art).unwrap_or(0) as i32;
                self.set_art_mode(MODES[((i + dir).rem_euclid(4)) as usize]);
            }
            Setting::Icons => {
                const SETS: [IconSet; 3] = [IconSet::Unicode, IconSet::Nerd, IconSet::Ascii];
                let i = SETS.iter().position(|m| *m == ui.icons).unwrap_or(0) as i32;
                let set = SETS[((i + dir).rem_euclid(3)) as usize];
                self.config.ui.icons = set;
                self.icons = Icons::for_set(set);
                self.force_redraw = true;
                self.info(match set {
                    IconSet::Unicode => tr!("Иконки: Unicode", "Icons: Unicode", "Ikonkalar: Unicode"),
                    IconSet::Nerd => tr!("Иконки: Nerd Font", "Icons: Nerd Font", "Ikonkalar: Nerd Font"),
                    IconSet::Ascii => tr!("Иконки: ASCII", "Icons: ASCII", "Ikonkalar: ASCII"),
                });
            }
        }
        self.save_prefs();
    }

    /// Switch the interface language: the next frame is drawn in it. Lists
    /// that came from a service keep their titles until they are loaded again.
    pub fn set_language(&mut self, lang: Language) {
        self.config.language = lang;
        navo_core::i18n::set(lang);
        self.force_redraw = true;
        self.info(tr!("Язык: русский", "Language: English", "Til: özbekça"));
    }

    /// Switch the colour pack: the whole UI takes the new palette at once,
    /// the cover accent is re-derived for it.
    pub fn set_theme(&mut self, kind: UiTheme) {
        let pal = Palette::for_theme(kind);
        self.config.ui.theme = kind;
        let base = self.config.ui.accent.as_deref().and_then(Rgb::parse).unwrap_or(pal.accent);
        self.theme = Theme::with_palette(pal, base, self.config.ui.transparent, self.config.ui.animations);
        self.theme.tick(self.t);
        if let Some(u) = self.now.as_ref().and_then(|t| t.cover_url.clone()) {
            self.apply_cover_accent(&u);
        }
        self.force_redraw = true;
        self.info(trf!("Тема: {}", "Theme: {}", "Mavzu: {}", pal.title()));
    }

    pub fn set_dynamic_theme(&mut self, on: bool) {
        self.config.ui.dynamic_theme = on;
        match self.now.as_ref().and_then(|t| t.cover_url.clone()) {
            Some(u) if on => self.apply_cover_accent(&u),
            _ => self.reset_accent(),
        }
        self.info(if on {
            tr!("Акцент из обложки", "Accent from the cover", "Urğu muqovadan")
        } else {
            tr!("Акцент темы", "Theme accent", "Mavzu urğusi")
        });
    }

    pub fn set_transparent(&mut self, on: bool) {
        self.config.ui.transparent = on;
        self.theme.transparent = on && !self.theme.pal.light;
        self.force_redraw = true;
        self.info(if on {
            tr!("Фон терминала виден", "Terminal background shows through", "Terminal foni körinadi")
        } else {
            tr!("Сплошной фон", "Solid background", "Yaxlit fon")
        });
    }

    pub fn set_animations(&mut self, on: bool) {
        self.config.ui.animations = on;
        self.theme.animations = on;
        self.info(if on {
            tr!("Анимации включены", "Animations on", "Animatsiyalar yoqildi")
        } else {
            tr!("Анимации выключены", "Animations off", "Animatsiyalar öçirildi")
        });
    }

    fn toggle_density(&mut self) {
        self.density = match self.density {
            Density::Comfortable => Density::Compact,
            Density::Compact => Density::Comfortable,
        };
        self.config.ui.density = self.density;
        self.info(match self.density {
            Density::Comfortable => tr!("Список: с обложками", "List: with covers", "Röyxat: muqovali"),
            Density::Compact => tr!("Список: компактный", "List: compact", "Röyxat: ixçam"),
        });
    }

    fn cycle_visualizer(&mut self, dir: i32) {
        const STYLES: [VisualizerStyle; 4] =
            [VisualizerStyle::Bars, VisualizerStyle::Mirror, VisualizerStyle::Wave, VisualizerStyle::Off];
        let i = STYLES.iter().position(|s| *s == self.viz).unwrap_or(0) as i32;
        self.viz = STYLES[((i + dir).rem_euclid(4)) as usize];
        self.config.ui.visualizer = self.viz;
        self.info(match self.viz {
            VisualizerStyle::Bars => {
                tr!("Визуализатор: столбцы", "Visualizer: bars", "Vizualizator: ustunlar")
            }
            VisualizerStyle::Mirror => {
                tr!("Визуализатор: зеркало", "Visualizer: mirror", "Vizualizator: közgu")
            }
            VisualizerStyle::Wave => tr!("Визуализатор: волна", "Visualizer: wave", "Vizualizator: tölqin"),
            VisualizerStyle::Off => tr!("Визуализатор выключен", "Visualizer off", "Vizualizator öçirildi"),
        });
    }

    /// Cover mode from the settings screen: `config.ui.art` plus what can
    /// actually be drawn now (Sixel needs the picker made at start-up).
    fn set_art_mode(&mut self, mode: ArtMode) {
        self.config.ui.art = mode;
        self.art = match mode {
            ArtMode::Off => ArtKind::Off,
            ArtMode::Blocks => ArtKind::Blocks,
            ArtMode::Auto | ArtMode::Sixel => {
                if self.picker.is_some() {
                    ArtKind::Sixel
                } else {
                    ArtKind::Blocks
                }
            }
        };
        self.force_redraw = true;
        self.info(match mode {
            ArtMode::Auto => tr!("Обложки: авто", "Covers: auto", "Muqovalar: avto"),
            ArtMode::Sixel => tr!("Обложки: Sixel", "Covers: Sixel", "Muqovalar: Sixel"),
            ArtMode::Blocks => tr!("Обложки: блоки", "Covers: blocks", "Muqovalar: bloklar"),
            ArtMode::Off => tr!("Обложки скрыты", "Covers hidden", "Muqovalar yaşirildi"),
        });
    }

    /// Write the preferences to `config.toml` off the UI thread. A failure
    /// comes back as [`AppEvent::ConfigSaved`] and lands in the status line.
    /// Snapshots and tests have no event channel and never touch the file.
    pub fn save_prefs(&mut self) {
        self.config.default_provider = Some(self.prov().kind);
        self.config.volume = self.snap.volume.clamp(0.0, 1.0);
        self.config.ui.visualizer = self.viz;
        self.config.ui.density = self.density;
        let cfg = self.config.clone();
        self.spawn(async move {
            let r = match tokio::task::spawn_blocking(move || cfg.save()).await {
                Ok(Ok(())) => Ok(()),
                Ok(Err(e)) => Err(e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            AppEvent::ConfigSaved(r)
        });
    }

    fn switch_provider(&mut self, to: usize) {
        if to >= self.providers.len() || to == self.active {
            return;
        }
        self.active = to;
        self.fullscreen = false;
        let logged = self.providers[to].logged_in();
        if !logged {
            self.view = View::Login;
        } else {
            if matches!(
                self.view,
                View::Login | View::Search | View::Tracks(_) | View::Playlists | View::Wave
            ) {
                self.view = View::Tracks(ListKey::Liked);
            }
            self.after_login(to);
        }
        let idx = match &self.view {
            View::Tracks(ListKey::Liked) => self.side_index(SideItem::Liked),
            _ => self.side.sel,
        };
        self.side = ListState { sel: idx, from: idx as f32, ..Default::default() };
        self.info(format!(
            "{} · {}",
            self.providers[to].kind.name(),
            if logged {
                tr!("готово", "ready", "tayyor")
            } else {
                tr!("нужно войти", "sign-in needed", "kiriş kerak")
            }
        ));
    }

    fn move_sel(&mut self, delta: i64) {
        let t = self.t;
        match self.focus {
            Pane::Sidebar => {
                let n = self.sidebar_items().len();
                if n == 0 {
                    return;
                }
                let idx = (self.side.sel as i64 + delta).clamp(0, n as i64 - 1) as usize;
                self.side.select(idx, t);
            }
            Pane::Main => {
                if self.view == View::Lyrics {
                    self.lyric_scroll = (self.lyric_scroll + delta as f32).max(0.0);
                    return;
                }
                let n = self.main_len();
                if n == 0 {
                    return;
                }
                let ls = self.list_state_mut();
                let idx = (ls.sel as i64 + delta).clamp(0, n as i64 - 1) as usize;
                ls.select(idx, t);
            }
        }
    }

    pub fn begin_login(&mut self) {
        let i = self.active;
        self.view = View::Login;
        let fields = self.providers[i].p.setup_fields();
        let needs_setup = matches!(self.providers[i].auth, Some(AuthState::NeedsSetup { .. }));
        if needs_setup && !fields.is_empty() {
            let message = match &self.providers[i].auth {
                Some(AuthState::NeedsSetup { message }) => message.clone(),
                _ => String::new(),
            };
            let values = vec![String::new(); fields.len()];
            self.providers[i].login = LoginUi::Setup { fields, values, focus: 0, message };
            return;
        }
        self.providers[i].login = LoginUi::Starting;
        let p = self.providers[i].p.clone();
        self.spawn(async move { AppEvent::LoginFlow(i, p.begin_login().await.map_err(|e| e.to_string())) });
    }

    fn cancel_login(&mut self) {
        let i = self.active;
        if matches!(self.providers[i].login, LoginUi::None) {
            return;
        }
        self.providers[i].login = LoginUi::None;
        let p = self.providers[i].p.clone();
        if self.tx.is_some() {
            tokio::spawn(async move { p.cancel_login().await });
        }
    }

    fn logout(&mut self) {
        let i = self.active;
        let p = self.providers[i].p.clone();
        self.spawn(async move { AppEvent::LoggedOut(i, p.logout().await.map_err(|e| e.to_string())) });
    }

    // ------------------------------------------------------------ events

    pub fn on_event(&mut self, ev: AppEvent) {
        match ev {
            AppEvent::Term(Event::Key(k)) if k.kind != KeyEventKind::Release && self.boot.is_some() => {
                // any key skips the boot sequence (Ctrl+C still quits)
                self.skip_boot();
                if k.modifiers.contains(KeyModifiers::CONTROL) && matches!(k.code, KeyCode::Char('c')) {
                    self.quit = true;
                }
            }
            AppEvent::Term(Event::Key(k)) if k.kind != KeyEventKind::Release => self.on_key(k),
            AppEvent::Term(Event::Mouse(m)) if self.boot.is_some() => {
                if matches!(m.kind, MouseEventKind::Down(_)) {
                    self.skip_boot();
                }
            }
            AppEvent::Term(Event::Mouse(m)) => self.on_mouse(m),
            AppEvent::Term(Event::Resize(..)) => self.force_redraw = true,
            AppEvent::Term(Event::Paste(s)) => {
                let t = self.t;
                if let Some(st) = self.search_editing() {
                    st.query.push_str(s.trim());
                    st.due = Some(t + 0.3);
                } else if let LoginUi::Setup { values, focus, .. } = &mut self.providers[self.active].login
                    && let Some(v) = values.get_mut(*focus)
                {
                    v.push_str(s.trim());
                }
            }
            AppEvent::Term(_) => {}
            AppEvent::Player(e) => self.on_player(e),
            AppEvent::Auth(i, state) => {
                let logged = matches!(state, AuthState::LoggedIn(_));
                self.providers[i].auth = Some(state);
                if logged {
                    self.after_login(i);
                } else if i == self.active
                    && !matches!(self.view, View::Queue | View::Lyrics | View::Settings)
                {
                    self.view = View::Login;
                }
            }
            AppEvent::List(i, key, r) => {
                if key == ListKey::Liked && r.is_ok() {
                    self.providers[i].liked_at = Some(self.t);
                }
                let v = match r {
                    Ok(t) => Load::Ready(Arc::new(t)),
                    Err(e) => {
                        self.error(&e);
                        Load::Failed(e)
                    }
                };
                self.providers[i].lists.insert(key, v);
            }
            AppEvent::Playlists(i, r) => {
                self.providers[i].playlists = match r {
                    Ok(p) => Load::Ready(p),
                    Err(e) => {
                        self.error(&e);
                        Load::Failed(e)
                    }
                };
            }
            AppEvent::Search(i, q, r) => {
                let s = &mut self.providers[i].search;
                if s.query.trim() == q {
                    s.shown = q;
                    s.results = match r {
                        Ok(r) => Load::Ready(r),
                        Err(e) => Load::Failed(e),
                    };
                    let key = format!("{}/search", self.providers[i].kind.id());
                    self.lists.insert(key, ListState::default());
                }
            }
            AppEvent::Lyrics(key, r) => {
                let v = match r {
                    Ok(l) => Load::Ready(l.map(Arc::new)),
                    Err(e) => Load::Failed(e),
                };
                self.lyrics.insert(key, v);
            }
            AppEvent::Opened(token, r) => {
                if token != self.play_token {
                    return;
                }
                self.opening = false;
                match r {
                    Ok(src) => {
                        let dur = self.now.as_ref().map(Track::duration);
                        self.player.load(src, dur, true);
                        self.snap_t = self.t;
                        if let Some(track) = self.now.clone() {
                            let cover = track.cover_url.as_deref().and_then(|u| self.covers.ready(u));
                            self.platform
                                .track_changed(&track, cover.as_ref().and_then(|c| c.path.as_deref()));
                            if self.queue.is_wave()
                                && let Some(i) = self.prov_index(track.provider)
                            {
                                let p = self.providers[i].p.clone();
                                self.feedback(p, WaveFeedback::Started { track });
                            }
                        }
                        self.last_platform = 0.0;
                    }
                    Err(e) => {
                        self.error(&e);
                        // skip unplayable tracks, but don't loop forever
                        if self.queue.remaining() > 0 {
                            self.queue.next();
                            self.open_current(true);
                        }
                    }
                }
            }
            AppEvent::Wave(i, start, r) => {
                self.wave_loading = false;
                match r {
                    Ok(tracks) if start => self.play_tracks(tracks, 0, QueueOrigin::Wave),
                    Ok(tracks) => {
                        if self.queue.is_wave() {
                            self.queue.append(tracks);
                        }
                    }
                    Err(e) => self.error(&e),
                }
                let _ = i;
            }
            AppEvent::LoginFlow(i, r) => match r {
                Ok(flow) => {
                    if let LoginFlow::Browser { url, .. } = &flow
                        && let Err(e) = open_browser(url)
                    {
                        tracing::warn!(error = %e, "could not open browser");
                    }
                    let poll = match &flow {
                        LoginFlow::DeviceCode { poll_interval, .. } => poll_interval.as_secs_f64().max(1.0),
                        LoginFlow::Browser { .. } => 1.0,
                    };
                    self.providers[i].login =
                        LoginUi::Flow { flow, started: self.t, next_poll: self.t + poll };
                }
                Err(e) => self.providers[i].login = LoginUi::Failed(e),
            },
            AppEvent::LoginPoll(i, r) => match r {
                Ok(LoginPoll::Pending) => {}
                Ok(LoginPoll::Done(profile)) => {
                    self.providers[i].login = LoginUi::None;
                    let name = profile.display_name.clone();
                    self.providers[i].auth = Some(AuthState::LoggedIn(profile));
                    self.info(trf!(
                        "Вы вошли как {name}",
                        "Signed in as {name}",
                        "{name} sifatida kirdingiz"
                    ));
                    self.after_login(i);
                }
                Ok(LoginPoll::Expired) => {
                    self.providers[i].login =
                        LoginUi::Failed(tr!("Код устарел", "The code expired", "Kod eskirdi").into())
                }
                Ok(LoginPoll::Denied(why)) => self.providers[i].login = LoginUi::Failed(why),
                Err(e) => self.providers[i].login = LoginUi::Failed(e),
            },
            AppEvent::Setup(i, r) => match r {
                Ok(()) => {
                    self.providers[i].login = LoginUi::None;
                    self.providers[i].auth = None;
                    self.check_auth(i);
                    self.info(tr!("Сохранено", "Saved", "Saqlandi"));
                }
                Err(e) => self.error(e),
            },
            AppEvent::LoggedOut(i, r) => match r {
                Ok(()) => {
                    let prov = &mut self.providers[i];
                    prov.auth = Some(AuthState::LoggedOut);
                    prov.lists.clear();
                    prov.liked_at = None;
                    prov.playlists = Load::Idle;
                    prov.search = SearchState::default();
                    if i == self.active {
                        self.view = View::Login;
                    }
                    self.info(tr!("Вы вышли из аккаунта", "Signed out", "Akkauntdan çiqdingiz"));
                }
                Err(e) => self.error(e),
            },
            AppEvent::Liked(i, track, liked, r) => {
                let prov = &mut self.providers[i];
                prov.likes_pending = prov.likes_pending.saturating_sub(1);
                if let Err(e) = r {
                    self.set_liked_local(&track.key(), !liked);
                    self.sync_liked(i, &track, !liked);
                    self.error(e);
                }
            }
            AppEvent::UpdateAvailable(v) => {
                self.status = Some(Status {
                    text: trf!(
                        "Вышла navo {v}. Обновить: navo update",
                        "navo {v} is out. Update: navo update",
                        "navo {v} çiqdi. Yangilaş: navo update"
                    ),
                    error: false,
                    until: self.t + 12.0,
                });
                self.update_available = Some(v);
            }
            AppEvent::LikedSync(i, rev, r) => {
                let prov = &self.providers[i];
                match r {
                    // a like toggled meanwhile: the copy on screen is newer
                    Ok(fresh) if prov.liked_rev == rev && prov.likes_pending == 0 => {
                        if matches!(prov.lists.get(&ListKey::Liked), Some(Load::Ready(_))) {
                            self.replace_liked(i, fresh);
                        }
                    }
                    Ok(_) => {}
                    Err(e) => tracing::debug!("liked refresh failed: {e}"),
                }
            }
            AppEvent::Cover(url, r) => {
                let is_now = self.now.as_ref().and_then(|t| t.cover_url.as_deref()) == Some(url.as_str());
                self.covers.insert(url.clone(), r);
                if is_now {
                    self.apply_cover_accent(&url);
                    if let (Some(track), Some(c)) = (self.now.clone(), self.covers.ready(&url))
                        && c.path.is_some()
                    {
                        self.platform.track_changed(&track, c.path.as_deref());
                    }
                    self.last_platform = 0.0;
                }
            }
            AppEvent::Sixel(url, w, h, p) => {
                self.covers.sixel_done(url, w, h, p);
            }
            AppEvent::ConfigSaved(r) => {
                if let Err(e) = r {
                    self.error(trf!(
                        "не удалось сохранить настройки: {e}",
                        "could not save the settings: {e}",
                        "sozlamalarni saqlab bölmadi: {e}"
                    ));
                }
            }
        }
    }

    fn on_player(&mut self, e: PlayerEvent) {
        match e {
            PlayerEvent::TrackEnded => {
                self.finish_current(true);
                if self.queue.advance().is_some() {
                    self.open_current(true);
                } else {
                    self.player.stop();
                }
            }
            PlayerEvent::Error(msg) => self.error(msg),
            PlayerEvent::StateChanged(_) => self.last_platform = 0.0,
        }
    }

    fn search_editing(&mut self) -> Option<&mut SearchState> {
        let s = &mut self.providers[self.active].search;
        (self.view == View::Search && s.editing).then_some(s)
    }

    fn on_key(&mut self, k: KeyEvent) {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && matches!(k.code, KeyCode::Char('c')) {
            self.quit = true;
            return;
        }
        if self.help {
            self.help = false;
            self.force_redraw = true;
            return;
        }
        // text input first
        let t = self.t;
        if let Some(s) = self.search_editing() {
            match k.code {
                KeyCode::Esc => {
                    s.editing = false;
                    if s.query.is_empty() {
                        self.view = View::Tracks(ListKey::Liked);
                    }
                }
                KeyCode::Enter | KeyCode::Down | KeyCode::Tab => {
                    s.editing = false;
                    s.due = Some(t);
                }
                KeyCode::Backspace => {
                    s.query.pop();
                    s.due = Some(t + 0.3);
                }
                KeyCode::Char('u') if ctrl => {
                    s.query.clear();
                    s.due = Some(t + 0.3);
                }
                KeyCode::Char(c) if !ctrl => {
                    s.query.push(c);
                    s.due = Some(t + 0.3);
                }
                _ => {}
            }
            return;
        }
        if self.view == View::Login && self.on_login_key(k) {
            return;
        }
        let shift = k.modifiers.contains(KeyModifiers::SHIFT);
        let in_settings = self.view == View::Settings && self.focus == Pane::Main && !self.fullscreen;
        match k.code {
            KeyCode::Char('q') => self.quit = true,
            // page keys for keyboards without PgUp/PgDn (Mac laptops)
            KeyCode::Char('d') if ctrl => self.move_sel(self.page as i64),
            KeyCode::Char('u') if ctrl => self.move_sel(-(self.page as i64)),
            KeyCode::Left if in_settings => self.change_setting(-1),
            KeyCode::Right if in_settings => self.change_setting(1),
            KeyCode::Esc if in_settings => self.close_settings(),
            KeyCode::Char('o') => {
                if self.view == View::Settings {
                    self.close_settings();
                } else {
                    self.open_settings();
                    self.focus = Pane::Main;
                }
            }
            KeyCode::Esc => {
                if self.fullscreen {
                    self.fullscreen = false;
                    self.force_redraw = true;
                } else if self.view == View::Search {
                    self.view = View::Tracks(ListKey::Liked);
                } else if self.focus == Pane::Main {
                    self.focus = Pane::Sidebar;
                }
            }
            KeyCode::Char(' ') => self.toggle(),
            KeyCode::Char('n') => self.next(),
            KeyCode::Char('p') => self.prev(),
            KeyCode::Left => self.seek_by(if shift { -30 } else { -5 }),
            KeyCode::Right => self.seek_by(if shift { 30 } else { 5 }),
            // `[` / `]`: ±30 s without a modifier (Shift+arrows are not
            // delivered by every terminal)
            KeyCode::Char('[') | KeyCode::Char('H') => self.seek_by(-30),
            KeyCode::Char(']') => self.seek_by(30),
            KeyCode::Char('L') if shift && ctrl => self.seek_by(30),
            KeyCode::Char('+') | KeyCode::Char('=') => self.volume_by(0.05),
            KeyCode::Char('-') | KeyCode::Char('_') => self.volume_by(-0.05),
            KeyCode::Char('j') | KeyCode::Down => self.move_sel(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_sel(-1),
            KeyCode::PageDown => self.move_sel(self.page as i64),
            KeyCode::PageUp => self.move_sel(-(self.page as i64)),
            KeyCode::Char('g') | KeyCode::Home => self.move_sel(-1_000_000),
            KeyCode::Char('G') | KeyCode::End => self.move_sel(1_000_000),
            KeyCode::Enter => match self.focus {
                Pane::Sidebar => {
                    let items = self.sidebar_items();
                    if let Some(item) = items.get(self.side.sel).copied() {
                        self.open_side(item);
                        if !matches!(item, SideItem::Playlist(_)) {
                            self.focus = Pane::Main;
                        }
                    }
                }
                Pane::Main => self.activate(),
            },
            KeyCode::Char('/') => {
                self.fullscreen = false;
                self.view = View::Search;
                self.focus = Pane::Main;
                self.providers[self.active].search.editing = true;
            }
            KeyCode::Tab | KeyCode::BackTab => {
                self.focus = if self.focus == Pane::Main { Pane::Sidebar } else { Pane::Main };
            }
            KeyCode::Char(c @ '1'..='5') => {
                let item = match c {
                    '1' => SideItem::Wave,
                    '2' => SideItem::Liked,
                    '3' => SideItem::Playlists,
                    '4' => SideItem::Queue,
                    _ => SideItem::Lyrics,
                };
                self.fullscreen = false;
                self.open_side(item);
                self.focus = Pane::Main;
            }
            KeyCode::Char('l') => self.toggle_like(),
            KeyCode::Char('s') => {
                let on = self.queue.toggle_shuffle();
                self.info(if on {
                    tr!("Перемешивание включено", "Shuffle on", "Aralaştiriş yoqildi")
                } else {
                    tr!("Перемешивание выключено", "Shuffle off", "Aralaştiriş öçirildi")
                });
            }
            KeyCode::Char('r') => {
                let m = self.queue.cycle_repeat();
                self.info(match m {
                    navo_core::RepeatMode::Off => tr!("Повтор выключен", "Repeat off", "Takrorlaş öçirildi"),
                    navo_core::RepeatMode::All => tr!("Повтор очереди", "Repeat queue", "Navbatni takrorlaş"),
                    navo_core::RepeatMode::One => tr!("Повтор трека", "Repeat track", "Trekni takrorlaş"),
                });
            }
            KeyCode::Char('v') => {
                self.cycle_visualizer(1);
                self.save_prefs();
            }
            KeyCode::Char('a') => {
                // the same cycle as before, now also written to `ui.art`
                let mode = match self.art {
                    ArtKind::Sixel => ArtMode::Blocks,
                    ArtKind::Blocks => ArtMode::Off,
                    ArtKind::Off => {
                        if self.picker.is_some() {
                            ArtMode::Sixel
                        } else {
                            ArtMode::Blocks
                        }
                    }
                };
                self.set_art_mode(mode);
                self.save_prefs();
            }
            KeyCode::Char('f') => {
                self.fullscreen = !self.fullscreen;
                self.force_redraw = true;
            }
            KeyCode::Char('d') => {
                self.toggle_density();
                self.save_prefs();
            }
            KeyCode::Char('t') => {
                self.fullscreen = false;
                self.view =
                    if self.view == View::Lyrics { View::Tracks(ListKey::Liked) } else { View::Lyrics };
                self.lyric_scroll = 0.0;
            }
            KeyCode::Char('P') => {
                let n = self.providers.len();
                if n > 1 {
                    self.switch_provider((self.active + 1) % n);
                }
            }
            KeyCode::Char('L') => {
                if self.prov().logged_in() {
                    self.logout();
                } else {
                    self.begin_login();
                }
            }
            KeyCode::Char('?') => {
                self.help = true;
            }
            _ => {}
        }
    }

    /// Keys on the login screen. Returns true when consumed.
    fn on_login_key(&mut self, k: KeyEvent) -> bool {
        let i = self.active;
        let t = self.t;
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match &mut self.providers[i].login {
            LoginUi::Setup { fields, values, focus, .. } => {
                match k.code {
                    KeyCode::Esc => {
                        self.providers[i].login = LoginUi::None;
                    }
                    KeyCode::Tab | KeyCode::Down => *focus = (*focus + 1) % fields.len().max(1),
                    KeyCode::BackTab | KeyCode::Up => {
                        *focus = (*focus + fields.len().max(1) - 1) % fields.len().max(1)
                    }
                    KeyCode::Backspace => {
                        if let Some(v) = values.get_mut(*focus) {
                            v.pop();
                        }
                    }
                    KeyCode::Char(c) if !ctrl => {
                        if let Some(v) = values.get_mut(*focus) {
                            v.push(c);
                        }
                    }
                    KeyCode::Enter => {
                        let missing = fields
                            .iter()
                            .zip(values.iter())
                            .any(|(f, v)| !f.optional && v.trim().is_empty() && f.current.is_none());
                        if missing {
                            self.error(tr!(
                                "Заполните обязательные поля",
                                "Fill in the required fields",
                                "Majburiy maydonlarni töldiring"
                            ));
                            return true;
                        }
                        let vals: Vec<(String, String)> = fields
                            .iter()
                            .zip(values.iter())
                            .filter(|(_, v)| !v.trim().is_empty())
                            .map(|(f, v)| (f.key.clone(), v.trim().to_string()))
                            .collect();
                        let p = self.providers[i].p.clone();
                        self.spawn(async move {
                            AppEvent::Setup(i, p.apply_setup(vals).await.map_err(|e| e.to_string()))
                        });
                    }
                    _ => {}
                }
                let _ = t;
                true
            }
            LoginUi::Flow { .. } | LoginUi::Starting => match k.code {
                KeyCode::Esc => {
                    self.cancel_login();
                    true
                }
                KeyCode::Char('q') | KeyCode::Char('P') | KeyCode::Char('?') => false,
                _ => true,
            },
            LoginUi::Failed(_) | LoginUi::None => match k.code {
                KeyCode::Enter => {
                    self.begin_login();
                    true
                }
                _ => false,
            },
        }
    }

    fn on_mouse(&mut self, m: MouseEvent) {
        let hit = self
            .hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains(ratatui::layout::Position::new(m.column, m.row)))
            .map(|(r, h)| (*r, h.clone()));
        match m.kind {
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                let d = if m.kind == MouseEventKind::ScrollDown { 3 } else { -3 };
                if matches!(hit, Some((_, Hit::Side(_) | Hit::SideScroll))) {
                    self.focus = Pane::Sidebar;
                } else {
                    self.focus = Pane::Main;
                }
                if matches!(hit, Some((_, Hit::Volume))) {
                    self.volume_by(if d > 0 { -0.05 } else { 0.05 });
                } else {
                    self.move_sel(d);
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if self.help {
                    self.help = false;
                    self.force_redraw = true;
                    return;
                }
                let Some((rect, hit)) = hit else { return };
                let t = self.t;
                match hit {
                    Hit::Provider(i) => self.switch_provider(i),
                    Hit::Side(i) => {
                        self.focus = Pane::Sidebar;
                        if let Some(item) = self.sidebar_items().get(i).copied() {
                            self.open_side(item);
                        }
                    }
                    Hit::SideScroll => {
                        // jump the cursor to the item at that fraction of the list
                        self.focus = Pane::Sidebar;
                        let n = self.sidebar_items().len();
                        if n > 0 {
                            let frac = (m.row.saturating_sub(rect.y)) as f32 / rect.height.max(1) as f32;
                            let idx = ((frac * n as f32) as usize).min(n - 1);
                            self.side.select(idx, t);
                        }
                    }
                    Hit::Row(i) => {
                        let was = self.focus == Pane::Main && self.list_state().sel == i;
                        self.focus = Pane::Main;
                        self.list_state_mut().select(i, t);
                        if was {
                            self.activate();
                        }
                    }
                    Hit::Progress => {
                        let frac = (m.column.saturating_sub(rect.x)) as f64 / rect.width.max(1) as f64;
                        let d = self.duration().as_secs_f64();
                        self.seek_to(Duration::from_secs_f64(frac * d));
                    }
                    Hit::Volume => {
                        let frac = (m.column.saturating_sub(rect.x) + 1) as f32 / rect.width.max(1) as f32;
                        let v = (frac * 20.0).round() / 20.0;
                        self.player.set_volume(v);
                        self.snap.volume = v;
                        self.config.volume = v;
                    }
                    Hit::Prev => self.prev(),
                    Hit::Toggle => self.toggle(),
                    Hit::Next => self.next(),
                    Hit::Shuffle => {
                        self.queue.toggle_shuffle();
                    }
                    Hit::Repeat => {
                        self.queue.cycle_repeat();
                    }
                    Hit::Search => {
                        self.view = View::Search;
                        self.providers[self.active].search.editing = true;
                    }
                    Hit::Help => self.help = true,
                    Hit::Close => {
                        self.fullscreen = false;
                        self.force_redraw = true;
                    }
                    Hit::Pack(i) => {
                        if let Some(kind) = UiTheme::ALL.get(i).copied()
                            && kind != self.config.ui.theme
                        {
                            self.set_theme(kind);
                            self.save_prefs();
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ per frame

    /// Advance clocks, poll the player and run timers. `now` is seconds since start.
    pub fn tick(&mut self, now: f64) {
        let dt = (now - self.t).clamp(0.0, 1.0);
        self.t = now;
        self.theme.tick(now);
        if self.boot_pending {
            self.boot_pending = false;
            self.boot = Some(now);
        }
        if self.boot.is_some_and(|b| now - b >= BOOT_SECS) {
            self.skip_boot();
        }
        // the sidebar sweeps once when it gets focus
        if self.focus != self.last_focus {
            if self.focus == Pane::Sidebar {
                self.side_focus_t0 = now;
            }
            self.last_focus = self.focus;
        }
        // header glitch: a 120 ms slice every 10–20 s
        if self.theme.fx() && now >= self.next_glitch {
            self.glitch_until = now + GLITCH_SECS;
            let jitter = ((now * 7919.0) as u64 % 10_000) as f64 / 1000.0;
            self.next_glitch = now + 10.0 + jitter;
        }

        // player snapshot + interpolation
        let snap = self.player.snapshot();
        if snap.position != self.snap.position || snap.state != self.snap.state {
            self.snap_pos = snap.position;
            self.snap_t = now;
        }
        if snap.state == PlayState::Playing {
            self.listened += dt;
            let extra = Duration::from_secs_f64((now - self.snap_t).clamp(0.0, 1.5));
            let dur = snap.duration.or_else(|| self.now.as_ref().map(Track::duration));
            let p = self.snap_pos + extra;
            self.pos = dur.map_or(p, |d| p.min(d));
        } else {
            self.pos = snap.position;
        }
        let state_changed = snap.state != self.last_state;
        self.last_state = snap.state;
        self.snap = snap;

        // spectrum: fast attack, smooth release
        self.player.spectrum(&mut self.raw_spectrum);
        let release = (-dt * 9.0).exp() as f32;
        for (s, r) in self.spectrum.iter_mut().zip(&self.raw_spectrum) {
            *s = if *r > *s { *s + (*r - *s) * 0.65 } else { *s * release + *r * (1.0 - release) };
        }
        // peak caps fall slowly; level follows the low end
        let fall = dt as f32 * 0.9;
        for (p, s) in self.peaks.iter_mut().zip(&self.spectrum) {
            *p = if *s >= *p { *s } else { (*p - fall).max(0.0) };
        }
        let low: f32 = self.spectrum.iter().take(BANDS / 8).sum::<f32>() / (BANDS / 8) as f32;
        self.level += (low.clamp(0.0, 1.0) - self.level) * (1.0 - (-dt * 14.0).exp() as f32);

        // lyrics follow the song
        if let Some(Load::Ready(Some(l))) = self.current_lyrics()
            && let Some(idx) = l.line_at(self.pos)
        {
            let target = idx as f32;
            let k = 1.0 - (-dt * 10.0).exp() as f32;
            self.lyric_scroll += (target - self.lyric_scroll) * k;
        }

        // status expiry
        if self.status.as_ref().is_some_and(|s| s.until < now) {
            self.status = None;
        }

        // debounced search
        let i = self.active;
        if let Some(due) = self.providers[i].search.due
            && due <= now
        {
            self.providers[i].search.due = None;
            let q = self.providers[i].search.query.trim().to_string();
            if q.is_empty() {
                self.providers[i].search.results = Load::Idle;
            } else if q != self.providers[i].search.shown
                || !matches!(self.providers[i].search.results, Load::Ready(_))
            {
                self.providers[i].search.results = Load::Loading;
                let p = self.providers[i].p.clone();
                self.spawn(async move {
                    let r = p.search(&q).await.map_err(|e| e.to_string());
                    AppEvent::Search(i, q, r)
                });
            }
        }

        // login polling
        for i in 0..self.providers.len() {
            if let LoginUi::Flow { flow, next_poll, .. } = &mut self.providers[i].login
                && *next_poll <= now
            {
                let interval = match flow {
                    LoginFlow::DeviceCode { poll_interval, .. } => poll_interval.as_secs_f64().max(1.0),
                    LoginFlow::Browser { .. } => 1.0,
                };
                *next_poll = now + interval;
                let p = self.providers[i].p.clone();
                self.spawn(
                    async move { AppEvent::LoginPoll(i, p.poll_login().await.map_err(|e| e.to_string())) },
                );
            }
        }

        // keep the wave flowing
        if self.queue.is_wave()
            && self.queue.remaining() < 3
            && !self.wave_loading
            && let Some(i) = self.queue.current().and_then(|t| self.prov_index(t.provider))
        {
            self.wave_loading = true;
            let recent: Vec<Track> = self.queue.tracks().iter().rev().take(5).cloned().collect();
            let p = self.providers[i].p.clone();
            self.spawn(async move {
                AppEvent::Wave(i, false, p.wave_next(&recent).await.map_err(|e| e.to_string()))
            });
        }

        // platform integration
        for key in self.platform.poll_keys() {
            match key {
                MediaKey::Play => self.player.play(),
                MediaKey::Pause => self.player.pause(),
                MediaKey::Toggle => self.toggle(),
                MediaKey::Next => self.next(),
                MediaKey::Previous => self.prev(),
                MediaKey::Stop => self.player.stop(),
                MediaKey::SeekTo(p) => self.seek_to(p),
                MediaKey::SeekBy(s) => self.seek_by(s),
            }
        }
        if state_changed
            || (self.is_playing() && now - self.last_platform >= 1.0)
            || self.last_platform == 0.0
        {
            self.last_platform = now.max(0.001);
            let cover_path = self
                .now
                .as_ref()
                .and_then(|t| t.cover_url.as_deref())
                .and_then(|u| self.covers.ready(u))
                .and_then(|c| c.path.clone());
            self.platform.update(&NowPlaying {
                track: self.now.clone(),
                state: self.snap.state,
                position: self.pos,
                cover_path,
            });
        }
    }

    /// Save preferences on exit.
    pub fn save_config(&mut self) {
        self.config.default_provider = Some(self.prov().kind);
        self.config.volume = self.snap.volume.clamp(0.0, 1.0);
        self.config.ui.visualizer = self.viz;
        self.config.ui.density = self.density;
        if let Err(e) = self.config.save() {
            tracing::warn!(error = %e, "could not save config");
        }
    }
}

/// Should `ui.art = "auto"` try the terminal's image protocol?
///
/// On Windows always. Windows Terminal is the default terminal on Windows 11,
/// and a console it takes over from the console host (PowerShell opened from
/// the Start menu, `navo` typed there) gets no `WT_SESSION`, so only the
/// capability query can tell: Windows Terminal 1.22+ answers with Sixel,
/// conhost and older versions answer without it and get blocks. With
/// `WT_SESSION` set Sixel is forced (see `make_picker`).
///
/// On macOS when the terminal is not known to lack images (Terminal.app gets
/// blocks without a query); elsewhere blocks, as before.
pub fn auto_images() -> bool {
    if cfg!(windows) || std::env::var_os("WT_SESSION").is_some() {
        return true;
    }
    cfg!(target_os = "macos") && TermCaps::detect().images != crate::term::ImageHint::None
}

/// Settings note when images are wanted but no picker was made at start-up.
fn image_restart_note() -> &'static str {
    if cfg!(target_os = "macos") {
        tr!(
            "графика после перезапуска в iTerm2, kitty, Ghostty или WezTerm",
            "pictures after a restart in iTerm2, kitty, Ghostty or WezTerm",
            "rasmlar qayta işga tuşirgandan keyin: iTerm2, kitty, Ghostty yoki WezTerm"
        )
    } else {
        tr!(
            "sixel после перезапуска в Windows Terminal",
            "sixel after a restart in Windows Terminal",
            "sixel Windows Terminalda qayta işga tuşirgandan keyin"
        )
    }
}

impl App {
    /// Short label of the active image protocol, e.g. "sixel · Windows Terminal".
    pub fn image_label(&self) -> String {
        use ratatui_image::picker::ProtocolType;
        let proto = match self.picker.as_ref().map(|p| p.protocol_type()) {
            Some(ProtocolType::Kitty) => "kitty",
            Some(ProtocolType::Iterm2) => "iterm2",
            Some(ProtocolType::Halfblocks) => tr!("блоки", "blocks", "bloklar"),
            Some(ProtocolType::Sixel) | None => "sixel",
        };
        let program = if self.term.program == crate::term::TermProgram::Other {
            if cfg!(windows) { "Windows Terminal" } else { tr!("терминал", "terminal", "terminal") }
        } else {
            self.term.program.name()
        };
        format!("{proto} · {program}")
    }
}

/// Open a URL in the default browser without blocking or printing.
pub fn open_browser(url: &str) -> std::io::Result<()> {
    use std::process::{Command, Stdio};
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ())
}
