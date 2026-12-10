//! Where navo keeps its files.
//!
//! Windows: `%APPDATA%\navo\` (config), `%LOCALAPPDATA%\navo\` (cache, data).
//! Set `NAVO_HOME` to keep everything in one folder (portable mode, tests).

use std::path::PathBuf;

fn home_override() -> Option<PathBuf> {
    std::env::var_os("NAVO_HOME").filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("", "", "navo")
}

fn ensure(p: PathBuf) -> PathBuf {
    let _ = std::fs::create_dir_all(&p);
    p
}

pub fn config_dir() -> PathBuf {
    ensure(match home_override() {
        Some(h) => h,
        None => dirs().map(|d| d.config_dir().to_path_buf()).unwrap_or_else(|| PathBuf::from(".navo")),
    })
}

pub fn data_dir() -> PathBuf {
    ensure(match home_override() {
        Some(h) => h.join("data"),
        None => {
            dirs().map(|d| d.data_local_dir().to_path_buf()).unwrap_or_else(|| PathBuf::from(".navo/data"))
        }
    })
}

pub fn cache_dir() -> PathBuf {
    ensure(match home_override() {
        Some(h) => h.join("cache"),
        None => dirs().map(|d| d.cache_dir().to_path_buf()).unwrap_or_else(|| PathBuf::from(".navo/cache")),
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

/// Per-provider data folder, e.g. for Spotify Soloist state.
pub fn provider_dir(provider: crate::ProviderKind) -> PathBuf {
    ensure(data_dir().join(provider.id()))
}
