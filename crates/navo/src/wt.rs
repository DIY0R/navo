//! Windows Terminal integration: a "navo" profile (JSON fragment) and
//! relaunching navo inside Windows Terminal when it was started in a bare
//! console window (Start menu / Explorer on systems where conhost is the default).

use anyhow::Context;
use std::path::PathBuf;

/// Stable GUID of the navo profile.
const PROFILE_GUID: &str = "{6f3b2c1e-8a4d-4e7b-9f21-5c0d7a3e9b43}";

/// `%LOCALAPPDATA%\Microsoft\Windows Terminal\Fragments\navo`
pub fn fragment_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|d| PathBuf::from(d).join("Microsoft").join("Windows Terminal").join("Fragments").join("navo"))
}

pub fn profile_installed() -> bool {
    fragment_dir().is_some_and(|d| d.join("navo.json").is_file())
}

/// Write the fragment: a dark, calm profile with Cascadia Code NF and acrylic.
pub fn install_profile() -> anyhow::Result<PathBuf> {
    let exe = std::env::current_exe().context("не удалось определить путь к navo.exe")?;
    let icon = exe.with_file_name("navo.ico");
    let dir = fragment_dir().context("переменная LOCALAPPDATA не задана")?;
    std::fs::create_dir_all(&dir)?;
    let mut profile = serde_json::json!({
        "name": "navo",
        "guid": PROFILE_GUID,
        "commandline": format!("\"{}\"", exe.display()),
        "startingDirectory": "%USERPROFILE%",
        "font": { "face": "Cascadia Code NF", "size": 11 },
        "padding": "12, 8",
        "opacity": 92,
        "useAcrylic": true,
        "colorScheme": "navo",
        "tabTitle": "navo",
        "suppressApplicationTitle": true,
        "closeOnExit": "always",
        "scrollbarState": "hidden",
        "bellStyle": "none",
        "cursorShape": "bar",
    });
    if icon.is_file() {
        profile["icon"] = serde_json::Value::String(icon.display().to_string());
    }
    let fragment = serde_json::json!({
        "profiles": [profile],
        "schemes": [{
            "name": "navo",
            "background": "#08090D",
            "foreground": "#EDEEF2",
            "cursorColor": "#6E83FF",
            "selectionBackground": "#2A3266",
            "black": "#101219",
            "red": "#F0657A",
            "green": "#4FD1A5",
            "yellow": "#E8C468",
            "blue": "#6E83FF",
            "purple": "#A78BFA",
            "cyan": "#22B8C4",
            "white": "#C9CDD6",
            "brightBlack": "#6B7180",
            "brightRed": "#F58A9A",
            "brightGreen": "#7BE0BE",
            "brightYellow": "#F0D58F",
            "brightBlue": "#93A2FF",
            "brightPurple": "#C4B1FD",
            "brightCyan": "#5FD3DC",
            "brightWhite": "#EDEEF2"
        }]
    });
    let path = dir.join("navo.json");
    std::fs::write(&path, serde_json::to_string_pretty(&fragment)?)?;
    Ok(path)
}

pub fn remove_profile() -> anyhow::Result<()> {
    if let Some(dir) = fragment_dir()
        && dir.exists()
    {
        std::fs::remove_dir_all(&dir)?;
    }
    Ok(())
}

/// On Windows: if navo got a fresh console window of its own (double click,
/// Start menu) outside Windows Terminal and WT is installed, start navo in WT
/// and return true — the caller should exit. Never relaunches when started
/// from an existing shell (cmd, PowerShell), inside WT, or with NAVO_NO_WT set.
#[cfg(windows)]
pub fn relaunch_in_terminal() -> bool {
    use std::process::Command;
    if std::env::var_os("WT_SESSION").is_some() || std::env::var_os("NAVO_NO_WT").is_some() {
        return false;
    }
    // Number of processes attached to our console: 1 = the console was created for us.
    let mut pids = [0u32; 4];
    // SAFETY: the buffer is valid for `pids.len()` u32 values.
    let n = unsafe {
        windows_sys::Win32::System::Console::GetConsoleProcessList(pids.as_mut_ptr(), pids.len() as u32)
    };
    if n != 1 {
        return false;
    }
    let Some(wt) = std::env::var_os("LOCALAPPDATA")
        .map(|d| PathBuf::from(d).join("Microsoft").join("WindowsApps").join("wt.exe"))
        .filter(|p| p.exists())
    else {
        return false;
    };
    let Ok(exe) = std::env::current_exe() else { return false };
    let mut cmd = Command::new(wt);
    cmd.args(["-w", "new"]);
    if profile_installed() {
        cmd.args(["-p", "navo"]);
    } else {
        cmd.arg("--title").arg("navo").arg(exe);
        cmd.args(std::env::args_os().skip(1));
    }
    cmd.env("NAVO_NO_WT", "1");
    cmd.spawn().is_ok()
}

#[cfg(not(windows))]
pub fn relaunch_in_terminal() -> bool {
    false
}
