//! User settings (`config.toml`). Unknown keys are ignored, missing keys get
//! defaults, so old configs keep working.

use crate::model::{ProviderKind, Quality};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub language: Language,
    /// Provider selected at start-up (last used when None).
    pub default_provider: Option<ProviderKind>,
    pub quality: Quality,
    /// 0.0..=1.0
    pub volume: f32,
    pub ui: UiConfig,
    pub integrations: IntegrationsConfig,
    pub spotify: SpotifyConfig,
    /// Look for a new navo release at start-up (at most every 12 hours) and
    /// mention it in the player.
    pub update_check: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: Language::default(),
            default_provider: None,
            quality: Quality::High,
            volume: 0.7,
            ui: UiConfig::default(),
            integrations: IntegrationsConfig::default(),
            spotify: SpotifyConfig::default(),
            update_check: true,
        }
    }
}

/// Interface language (`language = "ru"`). A first start without
/// `config.toml` takes the system language, see [`Language::system`]; a file
/// without the key keeps Russian, as before 0.4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Ru = 0,
    En = 1,
    Uz = 2,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    pub art: ArtMode,
    /// Take the accent colour from the album cover.
    pub dynamic_theme: bool,
    /// Fixed accent "#RRGGBB" (used when `dynamic_theme` is off or no cover).
    pub accent: Option<String>,
    pub visualizer: VisualizerStyle,
    pub show_lyrics: bool,
    /// Leave the terminal background untouched (acrylic shows through).
    pub transparent: bool,
    pub icons: IconSet,
    /// Target frames per second for animations / visualizer.
    pub fps: u16,
    /// Colour pack: `neon` (default, dark HUD), `calm` (the v0.1 look), or
    /// one of the other packs in [`UiTheme::ALL`]. Light packs always paint
    /// a solid background, whatever `transparent` says.
    pub theme: UiTheme,
    /// Track rows: `comfortable` (two lines with a thumbnail) or `compact` (one line).
    pub density: Density,
    /// Motion: glitches, decrypt effect, data rain. `false` = reduce motion.
    pub animations: bool,
    /// Short boot sequence at start-up (HUD-style dark packs only).
    pub boot: bool,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            art: ArtMode::Auto,
            dynamic_theme: true,
            accent: None,
            visualizer: VisualizerStyle::Bars,
            show_lyrics: true,
            transparent: true,
            icons: IconSet::Unicode,
            fps: 30,
            theme: UiTheme::Neon,
            density: Density::Comfortable,
            animations: true,
            boot: true,
        }
    }
}

/// Visual theme of the UI: a named colour pack. The palette, the display
/// name and whether the pack is light live in `navo-tui`; this is the id in
/// `config.toml` (`theme = "paper"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiTheme {
    /// Dark HUD with cyan / magenta accents and purposeful motion.
    #[default]
    Neon,
    /// Neutral greys with one accent; no glitch, rain or boot sequence.
    Calm,
    /// Dark: green phosphor CRT.
    Phosphor,
    /// Dark: amber CRT.
    Amber,
    /// Dark: synthwave sunset, deep violet with pink and orange.
    Synthwave,
    /// Light: warm paper, ink and one strong accent.
    Paper,
    /// Light: cool daylight white with blue.
    Day,
    /// Light: soft pastel lilac with rose.
    Pastel,
}

impl UiTheme {
    /// Every pack, in the order the settings screen lists them: dark first.
    pub const ALL: [UiTheme; 8] = [
        UiTheme::Neon,
        UiTheme::Calm,
        UiTheme::Phosphor,
        UiTheme::Amber,
        UiTheme::Synthwave,
        UiTheme::Paper,
        UiTheme::Day,
        UiTheme::Pastel,
    ];

    /// The id used in `config.toml` and on the command line.
    pub fn id(self) -> &'static str {
        match self {
            UiTheme::Neon => "neon",
            UiTheme::Calm => "calm",
            UiTheme::Phosphor => "phosphor",
            UiTheme::Amber => "amber",
            UiTheme::Synthwave => "synthwave",
            UiTheme::Paper => "paper",
            UiTheme::Day => "day",
            UiTheme::Pastel => "pastel",
        }
    }

    /// Is this a light pack (solid light background, dark text)?
    pub fn is_light(self) -> bool {
        matches!(self, UiTheme::Paper | UiTheme::Day | UiTheme::Pastel)
    }
}

impl std::str::FromStr for UiTheme {
    type Err = String;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let s = s.trim().to_ascii_lowercase();
        UiTheme::ALL
            .into_iter()
            .find(|t| t.id() == s)
            .ok_or_else(|| crate::trf!("неизвестная тема: {s}", "unknown theme: {s}", "nomaʼlum mavzu: {s}"))
    }
}

/// Row density of track lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    /// Two lines per track with a cover thumbnail.
    #[default]
    Comfortable,
    /// One line per track, no thumbnails.
    Compact,
}

/// How album covers are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArtMode {
    /// Images where the terminal supports them (Sixel in Windows Terminal;
    /// kitty, iTerm2 or Sixel graphics on macOS), coloured blocks elsewhere.
    #[default]
    Auto,
    /// Force the terminal's image protocol (Sixel when none is detected).
    Sixel,
    Blocks,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VisualizerStyle {
    #[default]
    Bars,
    Mirror,
    Wave,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconSet {
    /// Nerd Font glyphs (needs e.g. "Cascadia Code NF").
    Nerd,
    /// Plain Unicode symbols – works everywhere.
    #[default]
    Unicode,
    Ascii,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IntegrationsConfig {
    /// Media keys: Windows SMTC (with the volume flyout), macOS Now Playing
    /// (Control Center, AirPods).
    pub media_keys: bool,
    pub discord: bool,
    /// Discord application id for Rich Presence (None = navo's built-in id, if any).
    pub discord_app_id: Option<String>,
    pub notifications: bool,
}

impl Default for IntegrationsConfig {
    fn default() -> Self {
        Self { media_keys: true, discord: false, discord_app_id: None, notifications: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpotifyConfig {
    /// The user's own app Client ID from developer.spotify.com.
    pub client_id: Option<String>,
    pub engine: SpotifyEngine,
    /// Path to `soloist.exe`; None = look in navo's data dir.
    pub soloist_path: Option<PathBuf>,
    /// Name shown in the Spotify device list.
    pub device_name: String,
    /// Loopback port for the OAuth redirect (http://127.0.0.1:PORT/callback).
    pub redirect_port: u16,
}

impl Default for SpotifyConfig {
    fn default() -> Self {
        Self {
            client_id: None,
            engine: SpotifyEngine::Soloist,
            soloist_path: None,
            device_name: "navo".to_string(),
            redirect_port: 43821,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpotifyEngine {
    /// Official headless Spotify Soloist player, sound comes out of navo.
    #[default]
    Soloist,
    /// Remote-control the official Spotify app via Spotify Connect.
    Connect,
}

impl Config {
    /// Load from the default location; a missing file gives defaults.
    pub fn load() -> Result<Self> {
        Self::load_from(&crate::paths::config_file())
    }
    pub fn load_from(path: &Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(s) => toml::from_str(&s).map_err(|e| Error::other(format!("{}: {e}", path.display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Ok(Self { language: Language::system(), ..Self::default() })
            }
            Err(e) => Err(e.into()),
        }
    }
    pub fn save(&self) -> Result<()> {
        self.save_to(&crate::paths::config_file())
    }
    pub fn save_to(&self, path: &Path) -> Result<()> {
        let body = toml::to_string_pretty(self).map_err(Error::other)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, body)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_config_uses_defaults() {
        let c: Config = toml::from_str("volume = 0.3\n[ui]\nart = \"blocks\"\n").unwrap();
        assert_eq!(c.volume, 0.3);
        assert_eq!(c.ui.art, ArtMode::Blocks);
        assert!(c.ui.dynamic_theme);
        assert_eq!(c.spotify.redirect_port, 43821);
    }

    #[test]
    fn v0_1_config_loads_with_v0_2_defaults() {
        // a config written by navo 0.1 knows nothing about theme / density / animations / boot
        let old = "language = \"ru\"\nquality = \"high\"\nvolume = 0.5\n\n[ui]\nart = \"auto\"\n\
                   dynamic_theme = true\nvisualizer = \"bars\"\nshow_lyrics = true\ntransparent = true\n\
                   icons = \"unicode\"\nfps = 30\n";
        let c: Config = toml::from_str(old).unwrap();
        assert_eq!(c.ui.theme, UiTheme::Neon);
        assert_eq!(c.ui.density, Density::Comfortable);
        assert!(c.ui.animations);
        assert!(c.ui.boot);
        let c: Config = toml::from_str(
            "[ui]\ntheme = \"calm\"\ndensity = \"compact\"\nanimations = false\nboot = false\n",
        )
        .unwrap();
        assert_eq!(c.ui.theme, UiTheme::Calm);
        assert_eq!(c.ui.density, Density::Compact);
        assert!(!c.ui.animations);
        assert!(!c.ui.boot);
    }

    #[test]
    fn theme_ids_roundtrip() {
        for t in UiTheme::ALL {
            assert_eq!(t.id().parse::<UiTheme>(), Ok(t));
            let toml_s = format!("[ui]\ntheme = \"{}\"\n", t.id());
            let c: Config = toml::from_str(&toml_s).unwrap();
            assert_eq!(c.ui.theme, t);
            let back = toml::to_string(&c).unwrap();
            assert!(back.contains(&format!("theme = \"{}\"", t.id())), "{back}");
        }
        assert!("nope".parse::<UiTheme>().is_err());
        assert!(UiTheme::Paper.is_light() && !UiTheme::Neon.is_light());
        // an unknown pack in an old or hand-edited file is an error, not a crash
        assert!(toml::from_str::<Config>("[ui]\ntheme = \"plasma\"\n").is_err());
    }

    #[test]
    fn roundtrip() {
        let p = std::env::temp_dir().join(format!("navo-cfg-{}.toml", std::process::id()));
        let c = Config { default_provider: Some(ProviderKind::Yandex), ..Config::default() };
        c.save_to(&p).unwrap();
        assert_eq!(Config::load_from(&p).unwrap(), c);
        let _ = std::fs::remove_file(p);
    }
}
