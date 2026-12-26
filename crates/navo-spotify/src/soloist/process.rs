//! Finding, spawning and watching the `soloist` executable.

use navo_core::{Error, Result};
use navo_core::{tr, trf};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::watch;

pub const DOWNLOAD_PAGE: &str =
    "https://developer.spotify.com/documentation/soloist/reference/downloads-and-updates";
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Exit code of an expired build (builds live 90 days).
pub const EXIT_EXPIRED: i32 = 10;
const OUR_PID_FILE: &str = "navo-child.pid";

pub fn exe_name() -> &'static str {
    if cfg!(windows) { "soloist.exe" } else { "soloist" }
}

/// Spotify's archive for this OS and CPU, `None` when Spotify ships none
/// (Intel Macs, Windows on ARM).
pub fn download_asset() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some("soloist_release_windows_x86_64.zip"),
        ("macos", "aarch64") => Some("soloist_release_osx_arm64.tar.gz"),
        ("linux", "x86_64") => Some("soloist_release_x86_64.tar.gz"),
        ("linux", "aarch64") => Some("soloist_release_arm64.tar.gz"),
        ("linux", "arm") => Some("soloist_release_arm32.tar.gz"),
        _ => None,
    }
}

/// Why Soloist cannot work here at all, if so (user-facing, Russian).
pub fn platform_note() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "x86_64") => Some(tr!(
            "Spotify не выпускает Soloist для Mac на Intel — остаётся режим пульта (engine = \"connect\")",
            "Spotify does not ship Soloist for Intel Macs — use the remote mode (engine = \"connect\")",
            "Spotify Intel Mac uçun Soloist çiqarmaydi — pult rejimi qoladi (engine = \"connect\")"
        )),
        ("windows", "aarch64") => Some(tr!(
            "Spotify не выпускает Soloist для Windows на ARM — остаётся режим пульта (engine = \"connect\")",
            "Spotify does not ship Soloist for Windows on ARM — use the remote mode (engine = \"connect\")",
            "Spotify ARMdagi Windows uçun Soloist çiqarmaydi — pult rejimi qoladi (engine = \"connect\")"
        )),
        _ => None,
    }
}

/// Make a downloaded binary runnable: the executable bit (archives unpacked
/// by a browser lose it) and, on macOS, the quarantine attribute that would
/// make Gatekeeper kill the unsigned binary at start. Errors are ignored:
/// `spawn` reports the real problem.
#[cfg(unix)]
pub fn prepare_executable(exe: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = std::fs::metadata(exe) {
        let mode = meta.permissions().mode();
        if mode & 0o111 == 0 {
            let _ = std::fs::set_permissions(exe, std::fs::Permissions::from_mode(mode | 0o755));
            tracing::info!(path = %exe.display(), "soloist: set the executable bit");
        }
    }
    if cfg!(target_os = "macos") {
        let out = std::process::Command::new("xattr")
            .arg("-d")
            .arg("com.apple.quarantine")
            .arg(exe)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if out.is_ok_and(|s| s.success()) {
            tracing::info!(path = %exe.display(), "soloist: removed com.apple.quarantine");
        }
    }
}

#[cfg(not(unix))]
pub fn prepare_executable(_exe: &Path) {}

/// Configured path (file or folder), else `<navo data>/spotify/soloist/soloist(.exe)`.
pub fn locate(configured: Option<&Path>, default_dir: &Path) -> (PathBuf, bool) {
    let candidate = match configured {
        Some(p) if p.is_dir() => p.join(exe_name()),
        Some(p) => p.to_path_buf(),
        None => default_dir.join(exe_name()),
    };
    let exists = candidate.is_file();
    (candidate, exists)
}

/// What the log said so far.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LogInfo {
    pub ws_port: Option<u16>,
    pub device_id: Option<String>,
    pub waiting_for_login: bool,
    pub login_failed: bool,
    pub expired: bool,
}

/// Parse one stdout/stderr line (with `-v`). Lines look like
/// `09:50:11.277 I [/f:462   ] api: websocket server listening on 127.0.0.1:54321`.
pub fn scan_line(line: &str, info: &mut LogInfo) {
    let l = strip_ansi(line);
    if let Some(rest) = l.split("websocket server listening on ").nth(1) {
        info.ws_port = rest.trim().rsplit(':').next().and_then(|p| p.trim().parse().ok());
    }
    if let Some(rest) = l.split("device_id=").nth(1) {
        info.device_id = rest.split_whitespace().next().map(str::to_string);
    }
    let lower = l.to_ascii_lowercase();
    if lower.contains("waiting for login") {
        info.waiting_for_login = true;
    }
    if lower.contains("login failed") {
        info.login_failed = true;
    }
    if lower.contains("build expired") || lower.contains("client expired") {
        info.expired = true;
    }
    if lower.contains("logged in") || lower.contains("login successful") {
        info.waiting_for_login = false;
    }
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

pub struct SpawnPlan<'a> {
    pub exe: &'a Path,
    pub key: &'a str,
    pub device_name: &'a str,
    pub data_dir: &'a Path,
    pub cache_dir: &'a Path,
    pub initial_volume: Option<u8>,
    /// `--pair` instead of the daemon with WebSocket.
    pub pair_only: bool,
}

pub struct Spawned {
    pub child: Child,
    pub pid: Option<u32>,
    pub log: watch::Receiver<LogInfo>,
}

fn base_command(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub fn spawn(plan: &SpawnPlan<'_>) -> Result<Spawned> {
    std::fs::create_dir_all(plan.data_dir)?;
    std::fs::create_dir_all(plan.cache_dir)?;
    kill_orphan(plan.data_dir);
    for stale in ["ws.port", "ws.addr"] {
        let _ = std::fs::remove_file(plan.data_dir.join(stale));
    }
    prepare_executable(plan.exe);
    let mut cmd = base_command(plan.exe);
    cmd.arg("-n").arg(plan.device_name).arg("-k").arg(plan.key);
    cmd.arg("-D").arg(plan.data_dir).arg("-C").arg(plan.cache_dir).arg("-z").arg("1024");
    if plan.pair_only {
        cmd.arg("--pair");
    } else {
        if let Some(v) = plan.initial_volume {
            cmd.arg("-i").arg(v.min(100).to_string());
        }
        cmd.arg("-w").arg("127.0.0.1:0");
    }
    cmd.arg("-v");
    let mut child = cmd.spawn().map_err(|e| spawn_error(plan.exe, e))?;
    let pid = child.id();
    if let Some(pid) = pid {
        let _ = std::fs::write(plan.data_dir.join(OUR_PID_FILE), pid.to_string());
    }
    let (tx, rx) = watch::channel(LogInfo::default());
    let tx = Arc::new(Mutex::new(tx));
    let key = plan.key.to_string();
    if let Some(out) = child.stdout.take() {
        tokio::spawn(pump(out, tx.clone(), key.clone()));
    }
    if let Some(err) = child.stderr.take() {
        tokio::spawn(pump(err, tx, key));
    }
    Ok(Spawned { child, pid, log: rx })
}

fn spawn_error(exe: &Path, e: std::io::Error) -> Error {
    match e.kind() {
        std::io::ErrorKind::NotFound => {
            Error::NeedsSetup(trf!("не найден {}", "{} not found", "{} topilmadi", exe.display()))
        }
        std::io::ErrorKind::PermissionDenied => Error::NeedsSetup(trf!(
            "нет прав на запуск {}",
            "no permission to run {}",
            "{} ni işga tuşirişga ruxsat yöq",
            exe.display()
        )),
        // 193 = ERROR_BAD_EXE_FORMAT, 8 = ENOEXEC, 86 = EBADARCH (macOS "Bad CPU type")
        _ if matches!(e.raw_os_error(), Some(193) | Some(8) | Some(86)) => {
            Error::NeedsSetup(match download_asset() {
                Some(asset) => trf!(
                    "эта сборка Soloist не для вашей системы — скачайте {asset}",
                    "this Soloist build is not for your system — download {asset}",
                    "bu Soloist yiğmasi tizimingiz uçun emas — {asset} ni yuklab oling"
                ),
                None => platform_note()
                    .unwrap_or(tr!(
                        "эта сборка Soloist не для вашей системы",
                        "this Soloist build is not for your system",
                        "bu Soloist yiğmasi tizimingiz uçun emas"
                    ))
                    .to_string(),
            })
        }
        _ => Error::Playback(trf!(
            "не удалось запустить Soloist: {e}",
            "could not start Soloist: {e}",
            "Soloistni işga tuşirib bölmadi: {e}"
        )),
    }
}

async fn pump<R: AsyncRead + Unpin>(r: R, tx: Arc<Mutex<watch::Sender<LogInfo>>>, key: String) {
    let mut lines = BufReader::new(r).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let safe = if key.is_empty() { line } else { line.replace(&key, "***") };
        tracing::debug!(target: "soloist", "{safe}");
        let tx = tx.lock().unwrap_or_else(|e| e.into_inner());
        tx.send_modify(|info| scan_line(&safe, info));
    }
}

/// Port from the log or from `<data>/ws.port`; `None` on timeout / exit.
pub async fn wait_for_port(
    child: &mut Child,
    log: &mut watch::Receiver<LogInfo>,
    data_dir: &Path,
    timeout: Duration,
) -> Result<u16> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if let Some(p) = log.borrow().ws_port {
            return Ok(p);
        }
        if let Some(p) = read_port_file(data_dir) {
            return Ok(p);
        }
        if let Ok(Some(status)) = child.try_wait() {
            // give the log pumps a moment to read the last lines
            tokio::time::sleep(Duration::from_millis(100)).await;
            return Err(exit_error(status.code(), &log.borrow()));
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(Error::Playback(
                tr!(
                    "Soloist не открыл WebSocket вовремя",
                    "Soloist did not open its WebSocket in time",
                    "Soloist WebSocketni vaqtida oçmadi"
                )
                .into(),
            ));
        }
        let _ = tokio::time::timeout(Duration::from_millis(250), log.changed()).await;
    }
}

pub fn read_port_file(data_dir: &Path) -> Option<u16> {
    std::fs::read_to_string(data_dir.join("ws.port")).ok()?.trim().parse().ok().filter(|p| *p != 0)
}

pub fn exit_error(code: Option<i32>, log: &LogInfo) -> Error {
    if code == Some(EXIT_EXPIRED) || log.expired {
        return Error::NeedsSetup(trf!(
            "сборка Soloist устарела (живёт 90 дней) — скачайте новую: {DOWNLOAD_PAGE}",
            "the Soloist build expired (it lives 90 days) — download a new one: {DOWNLOAD_PAGE}",
            "Soloist yiğmasi eskirdi (90 kun yaşaydi) — yangisini yuklab oling: {DOWNLOAD_PAGE}"
        ));
    }
    if log.login_failed {
        return Error::NeedsSetup(
            tr!("Soloist не принял API-ключ — создайте новый на developer.spotify.com/dashboard и введите его в настройках", "Soloist rejected the API key — create a new one at developer.spotify.com/dashboard and enter it in the settings", "Soloist API kalitini qabul qilmadi — developer.spotify.com/dashboard da yangisini yarating va sozlamalarga kiriting").into(),
        );
    }
    Error::Playback(match code {
        Some(c) => trf!("Soloist завершился с кодом {c}", "Soloist exited with code {c}", "Soloist {c} kodi bilan yakunlandi"),
        // killed by a signal: on macOS that is what Gatekeeper does to a
        // quarantined binary it does not trust
        None if cfg!(target_os = "macos") => {
            tr!("Soloist был остановлен системой — разрешите его запуск в Системных настройках → \
             Конфиденциальность и безопасность, или снимите карантин: xattr -d com.apple.quarantine <путь к soloist>", "macOS stopped Soloist — allow it in System Settings → \
             Privacy & Security, or remove the quarantine: xattr -d com.apple.quarantine <path to soloist>", "Soloistni macOS töxtatdi — System Settings → Privacy & Security bölimida \
             ruxsat bering yoki karantinni olib taşlang: xattr -d com.apple.quarantine <soloist yöli>")
                .into()
        }
        None => tr!("Soloist завершился", "Soloist exited", "Soloist yakunlandi").into(),
    })
}

/// A Soloist left behind by a crashed navo holds the data-dir lock. Kill it
/// only if `soloist.pid` matches the pid navo itself recorded.
fn kill_orphan(data_dir: &Path) {
    let read =
        |name| std::fs::read_to_string(data_dir.join(name)).ok().and_then(|s| s.trim().parse::<u32>().ok());
    let (Some(ours), Some(theirs)) = (read(OUR_PID_FILE), read("soloist.pid")) else { return };
    if ours != theirs {
        return;
    }
    tracing::info!("soloist: killing orphaned soloist pid {ours}");
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("taskkill");
        c.args(["/PID", &ours.to_string(), "/F"]).creation_flags(CREATE_NO_WINDOW);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = std::process::Command::new("kill");
        c.args(["-TERM", &ours.to_string()]);
        c
    };
    let _ = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    let _ = std::fs::remove_file(data_dir.join("soloist.pid"));
    std::thread::sleep(Duration::from_millis(500));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_lines() {
        let mut i = LogInfo::default();
        scan_line(
            "09:50:11.277 I [/f:462   ] ready, device_name=navo device_id=70623e1b-ddb7-411c-8fb7-06be482a580e",
            &mut i,
        );
        scan_line(
            "\u{1b}[32m09:50:11.300 I [/f:1] api: websocket server listening on 127.0.0.1:54321\u{1b}[0m",
            &mut i,
        );
        scan_line("09:50:12.000 I waiting for login — connect to \"navo\" from your Spotify app", &mut i);
        assert_eq!(i.ws_port, Some(54321));
        assert_eq!(i.device_id.as_deref(), Some("70623e1b-ddb7-411c-8fb7-06be482a580e"));
        assert!(i.waiting_for_login);
        scan_line("E login failed: make sure --api-key is valid", &mut i);
        assert!(i.login_failed);
        assert!(matches!(exit_error(Some(1), &i), Error::NeedsSetup(_)));
        assert!(
            matches!(exit_error(Some(10), &LogInfo::default()), Error::NeedsSetup(m) if m.contains("90"))
        );
        assert!(matches!(exit_error(Some(3), &LogInfo::default()), Error::Playback(_)));
    }

    #[cfg(unix)]
    #[test]
    fn prepare_sets_the_executable_bit() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("navo-sol-prep-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join(exe_name());
        std::fs::write(&exe, b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o644)).unwrap();
        prepare_executable(&exe);
        assert_eq!(std::fs::metadata(&exe).unwrap().permissions().mode() & 0o111, 0o111);
        // a second call is a no-op, a missing file is not an error
        prepare_executable(&exe);
        prepare_executable(&dir.join("missing"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn platform_facts_are_consistent() {
        // exactly one of "there is an archive" / "there is a reason there is none" holds on the
        // platforms navo ships for
        if matches!(std::env::consts::OS, "windows" | "macos" | "linux") {
            assert!(download_asset().is_some() || platform_note().is_some());
        }
        assert!(matches!(exit_error(None, &LogInfo::default()), Error::Playback(_)));
    }

    #[test]
    fn locate_paths() {
        let dir = std::env::temp_dir().join(format!("navo-sol-loc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (p, ok) = locate(None, &dir);
        assert_eq!(p, dir.join(exe_name()));
        assert!(!ok);
        std::fs::write(dir.join(exe_name()), b"").unwrap();
        assert!(locate(Some(&dir), Path::new("/nonexistent")).1);
        assert!(locate(Some(&dir.join(exe_name())), Path::new("/nonexistent")).1);
        std::fs::write(dir.join("ws.port"), "40123\n").unwrap();
        assert_eq!(read_port_file(&dir), Some(40123));
        let _ = std::fs::remove_dir_all(dir);
    }
}
