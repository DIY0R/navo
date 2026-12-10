//! "Now playing" toasts (Windows).

use navo_core::Track;
use std::path::{Path, PathBuf};

/// Which AUMID to show toasts under.
///
/// Toasts from unpackaged apps only appear when the AUMID belongs to a
/// Start-menu shortcut. The installer creates `navo.lnk` with AUMID
/// `DIY0R.navo`; without it we borrow PowerShell's registered AUMID so the
/// toast still shows (attributed to "Windows PowerShell").
pub fn resolve_aumid(app_name: &str, aumid: &'static str) -> &'static str {
    if shortcut_exists(app_name) {
        aumid
    } else {
        tracing::info!("no Start-menu shortcut for {aumid}; toasts use PowerShell's AUMID");
        tauri_winrt_notification::Toast::POWERSHELL_APP_ID
    }
}

fn shortcut_exists(app_name: &str) -> bool {
    let file = format!("{app_name}.lnk");
    let dirs: [Option<PathBuf>; 2] = [
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(r"Microsoft\Windows\Start Menu\Programs")),
        std::env::var_os("ProgramData")
            .map(|a| PathBuf::from(a).join(r"Microsoft\Windows\Start Menu\Programs")),
    ];
    dirs.into_iter().flatten().any(|d| d.join(&file).exists() || d.join(app_name).join(&file).exists())
}

pub fn show(aumid: &str, track: &Track, cover: Option<&Path>) {
    use tauri_winrt_notification::{Duration, IconCrop, Toast};
    let title = track.full_title();
    let artist = track.artist_line();
    let mut toast = Toast::new(aumid).title(&title).text1(&artist).duration(Duration::Short).sound(None);
    if let Some(album) = &track.album {
        toast = toast.text2(&album.title);
    }
    if let Some(cover) = cover.filter(|p| p.is_absolute() && p.exists()) {
        toast = toast.icon(cover, IconCrop::Square, "");
    }
    if let Err(e) = toast.show() {
        tracing::debug!("toast failed: {e:?}");
    }
}
