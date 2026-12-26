//! Windows Terminal integration: a "navo" profile (JSON fragment) and
//! relaunching navo inside Windows Terminal when it was started in a bare
//! console window (Start menu / Explorer on systems where conhost is the default).

use anyhow::Context;
use navo_core::tr;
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

/// Write the fragment: a dark neon profile with acrylic.
///
/// The font is Cascadia Mono: it ships with Windows 11 and with Windows Terminal.
/// "Cascadia Code NF" is not installed by default, and naming a missing font
/// makes Windows Terminal show a warning every time the profile opens.
pub fn install_profile() -> anyhow::Result<PathBuf> {
    let exe = std::env::current_exe().context(tr!(
        "не удалось определить путь к navo.exe",
        "could not find the path to navo.exe",
        "navo.exe yölini aniqlab bölmadi"
    ))?;
    let icon = exe.with_file_name("navo.ico");
    let dir = fragment_dir().context(tr!(
        "переменная LOCALAPPDATA не задана",
        "LOCALAPPDATA is not set",
        "LOCALAPPDATA özgaruvçisi berilmagan"
    ))?;
    std::fs::create_dir_all(&dir)?;
    let mut profile = serde_json::json!({
        "name": "navo",
        "guid": PROFILE_GUID,
        "commandline": format!("\"{}\"", exe.display()),
        "startingDirectory": "%USERPROFILE%",
        "font": { "face": "Cascadia Mono", "size": 11 },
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
            "background": "#07070D",
            "foreground": "#E8F0FF",
            "cursorColor": "#00E5FF",
            "selectionBackground": "#123A4A",
            "black": "#0E1220",
            "red": "#FF3B6B",
            "green": "#B6FF3B",
            "yellow": "#FFD23F",
            "blue": "#4D7CFF",
            "purple": "#FF2BD6",
            "cyan": "#00E5FF",
            "white": "#C9D4EA",
            "brightBlack": "#56628A",
            "brightRed": "#FF7096",
            "brightGreen": "#CFFF7A",
            "brightYellow": "#FFE27A",
            "brightBlue": "#8AA6FF",
            "brightPurple": "#FF74E4",
            "brightCyan": "#7CF3FF",
            "brightWhite": "#F4F8FF"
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
