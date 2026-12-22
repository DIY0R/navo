//! Where navo keeps its files.
//!
//! Windows: `%APPDATA%\navo\config.toml`; logs, the token fallback, Spotify
//! Soloist and the cover cache live in `%LOCALAPPDATA%\navo\`.
//! Linux: `~/.config/navo`, `~/.local/share/navo`, `~/.cache/navo`.
//! macOS: `~/Library/Application Support/navo/` for the config, the log,
//! `secrets.json` and Soloist; `~/Library/Caches/navo/` for covers.
//! Set `NAVO_HOME` to keep everything in one folder (portable mode, tests).

use std::path::PathBuf;

fn home_override() -> Option<PathBuf> {
    std::env::var_os("NAVO_HOME").filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn base() -> Option<directories::BaseDirs> {
    directories::BaseDirs::new()
}

fn ensure(p: PathBuf) -> PathBuf {
    let _ = std::fs::create_dir_all(&p);
    p
}

/// Windows `%APPDATA%\navo`, Linux `~/.config/navo`,
/// macOS `~/Library/Application Support/navo`.
pub fn config_dir() -> PathBuf {
    ensure(match home_override() {
        Some(h) => h,
        None => base().map(|b| b.config_dir().join("navo")).unwrap_or_else(|| PathBuf::from(".navo")),
    })
}

/// Windows `%LOCALAPPDATA%\navo`, Linux `~/.local/share/navo`,
/// macOS `~/Library/Application Support/navo` (same folder as the config).
pub fn data_dir() -> PathBuf {
    ensure(match home_override() {
        Some(h) => h.join("data"),
        None => {
            base().map(|b| b.data_local_dir().join("navo")).unwrap_or_else(|| PathBuf::from(".navo/data"))
        }
    })
}

/// Windows `%LOCALAPPDATA%\navo\cache`, Linux `~/.cache/navo`,
/// macOS `~/Library/Caches/navo`.
pub fn cache_dir() -> PathBuf {
    ensure(match home_override() {
        Some(h) => h.join("cache"),
        None if cfg!(windows) => data_dir().join("cache"),
        None => base().map(|b| b.cache_dir().join("navo")).unwrap_or_else(|| PathBuf::from(".navo/cache")),
    })
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.toml")
}

pub fn covers_dir() -> PathBuf {
    ensure(cache_dir().join("covers"))
}

pub fn log_file() -> PathBuf {
    data_dir().join("navo.log")
}

/// Per-provider data folder, e.g. `%LOCALAPPDATA%\navo\spotify` for Soloist
/// (`~/Library/Application Support/navo/spotify` on macOS).
pub fn provider_dir(provider: crate::ProviderKind) -> PathBuf {
    ensure(data_dir().join(provider.id()))
}
