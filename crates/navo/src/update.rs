//! `navo update`: replace this binary with the latest GitHub release, and the
//! quiet check behind the "new version" notice in the player.
//!
//! The archive must match the release's `SHA256SUMS.txt`, and the new binary
//! must answer `--version` with the expected version before it replaces the
//! old one. Windows can't overwrite a running `.exe` but can rename it: the
//! old one becomes `navo.old.exe` and is deleted on a later start. On Linux
//! and macOS the new file is written next to the old one and renamed over it:
//! macOS caches code signatures per inode, so the old binary is never written
//! into (that would kill a running navo).

use anyhow::{Context, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const REPO: &str = "DIY0R/navo";
/// How long the player reuses the answer of its last check.
const CHECK_EVERY: Duration = Duration::from_secs(12 * 3600);

/// `major.minor.patch`; a `-pre` / `+build` suffix is ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u64, u64, u64);

impl Version {
    pub fn parse(s: &str) -> Option<Self> {
        let core = s.trim().trim_start_matches('v').split(['-', '+']).next()?;
        let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
        let v = Self(it.next()??, it.next()??, it.next()??);
        it.next().is_none().then_some(v)
    }
    pub fn current() -> Self {
        Self::parse(navo_core::VERSION).expect("the crate version is x.y.z")
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Deserialize)]
struct ReleaseDto {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

pub struct Release {
    pub version: Version,
    pub url: String,
    assets: Vec<Asset>,
}

impl Release {
    fn asset(&self, name: &str) -> anyhow::Result<&Asset> {
        self.assets.iter().find(|a| a.name == name).with_context(|| format!("в релизе нет файла {name}"))
    }
}

fn client(timeout: Duration) -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(navo_core::USER_AGENT)
        .connect_timeout(Duration::from_secs(10))
        .timeout(timeout)
        .build()?)
}

/// The latest published release.
pub async fn latest(http: &reqwest::Client) -> anyhow::Result<Release> {
    let r = http
        .get(format!("https://api.github.com/repos/{REPO}/releases/latest"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .context("GitHub не отвечает")?;
    if !r.status().is_success() {
        bail!("GitHub ответил {}", r.status());
    }
    let dto: ReleaseDto = serde_json::from_str(&r.text().await?).context("неожиданный ответ GitHub")?;
    let version = Version::parse(&dto.tag_name)
        .with_context(|| format!("непонятная версия релиза: {}", dto.tag_name))?;
    Ok(Release { version, url: dto.html_url, assets: dto.assets })
}

/// This platform's archive in the release of `v`.
fn archive_name(v: Version) -> anyhow::Result<String> {
    archive_name_for(v, std::env::consts::OS, std::env::consts::ARCH)
}

/// The release archive for `os`/`arch` as `std::env::consts` names them.
/// Windows and Linux ship x86_64 only; macOS ships Apple Silicon and Intel.
fn archive_name_for(v: Version, os: &str, arch: &str) -> anyhow::Result<String> {
    let target = match (os, arch) {
        ("windows", "x86_64") => "x86_64-pc-windows-msvc",
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        _ => bail!("готовых сборок для {os} на {arch} нет, соберите navo из исходников"),
    };
    let ext = if os == "windows" { "zip" } else { "tar.gz" };
    Ok(format!("navo-{v}-{target}.{ext}"))
}

/// The hash `SHA256SUMS.txt` lists for `name` (lowercase hex).
fn listed_sha256(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut it = line.split_whitespace();
        let hash = it.next()?;
        let file = it.next()?.trim_start_matches('*');
        (file == name).then(|| hash.to_ascii_lowercase())
    })
}

fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// The `navo` binary inside a release archive.
#[cfg(windows)]
fn extract_binary(archive: &[u8]) -> anyhow::Result<Vec<u8>> {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(archive)).context("архив повреждён")?;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let name = f.name()?.replace('\\', "/");
        if f.is_file() && name.rsplit('/').next() == Some("navo.exe") {
            let mut out = Vec::with_capacity(f.size() as usize);
            f.read_to_end(&mut out)?;
            return Ok(out);
        }
    }
    bail!("в архиве нет navo.exe")
}

/// The `navo` binary inside a release archive.
#[cfg(not(windows))]
fn extract_binary(archive: &[u8]) -> anyhow::Result<Vec<u8>> {
    use std::io::Read;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(archive));
    for entry in tar.entries().context("архив повреждён")? {
        let mut e = entry?;
        if e.header().entry_type().is_file() && e.path()?.file_name() == Some("navo".as_ref()) {
            let mut out = Vec::new();
            e.read_to_end(&mut out)?;
            return Ok(out);
        }
    }
    bail!("в архиве нет navo")
}

async fn download(http: &reqwest::Client, asset: &Asset) -> anyhow::Result<Vec<u8>> {
    let mut r = http
        .get(&asset.browser_download_url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .with_context(|| format!("не удалось скачать {}", asset.name))?;
    let total = r.content_length().unwrap_or(asset.size).max(1);
    let mut out = Vec::with_capacity(total as usize);
    let label = format!("Скачиваю {} ({:.1} МБ)", asset.name, total as f64 / 1_048_576.0);
    // a live percentage on a terminal; a log gets one line
    let live = std::io::stdout().is_terminal();
    if !live {
        println!("  {label}");
    }
    let mut shown = None;
    let mut stdout = std::io::stdout();
    while let Some(chunk) = r.chunk().await.context("загрузка прервалась")? {
        out.extend_from_slice(&chunk);
        let pct = (out.len() as u64 * 100 / total).min(100);
        if live && shown != Some(pct) {
            shown = Some(pct);
            let _ = write!(stdout, "\r  {label}  {pct:>3}%");
            let _ = stdout.flush();
        }
    }
    if live {
        println!();
    }
    Ok(out)
}

const OLD_PREFIX: &str = "navo.old";

/// The binary to replace: the running one, unless it is a development build.
fn target_exe() -> anyhow::Result<PathBuf> {
    let exe = std::env::current_exe().context("не удалось найти, где лежит navo")?;
    // follow a symlink such as ~/.local/bin/navo (Windows paths stay as they are)
    let exe = if cfg!(windows) { exe } else { std::fs::canonicalize(&exe).unwrap_or(exe) };
    if is_dev_build(&exe) {
        bail!("это сборка из исходников ({}), её обновляют через git и cargo", exe.display());
    }
    Ok(exe)
}

/// `…/<target dir>/[<triple>/]{debug,release}/navo`: cargo marks its target
/// directory with `CACHEDIR.TAG`.
fn is_dev_build(exe: &Path) -> bool {
    let profile = exe.parent().and_then(Path::file_name).is_some_and(|d| d == "debug" || d == "release");
    profile && exe.ancestors().skip(2).take(2).any(|d| d.join("CACHEDIR.TAG").is_file())
}

/// Put `bin` in place of `exe` after checking that it runs and reports `want`.
fn install(exe: &Path, bin: &[u8], want: Version) -> anyhow::Result<()> {
    let dir = exe.parent().context("непонятная папка navo")?;
    let new = dir.join(if cfg!(windows) { "navo.new.exe" } else { ".navo.new" });
    if let Err(e) = std::fs::write(&new, bin) {
        bail!(
            "нет прав на запись в {} ({e}). Обновите navo установщиком или командой из README",
            dir.display()
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755))?;
    }
    let ok = std::process::Command::new(&new)
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).contains(&want.to_string()));
    if !ok {
        let _ = std::fs::remove_file(&new);
        bail!("скачанная версия не запустилась, старая оставлена как была");
    }
    swap(exe, &new)
}

#[cfg(windows)]
fn swap(exe: &Path, new: &Path) -> anyhow::Result<()> {
    // a previous navo.old.exe may still be running: then pick another name
    let mut old = exe.with_file_name(format!("{OLD_PREFIX}.exe"));
    if old.exists() && std::fs::remove_file(&old).is_err() {
        old = exe.with_file_name(format!("{OLD_PREFIX}-{}.exe", std::process::id()));
    }
    std::fs::rename(exe, &old).context("не удалось убрать старый navo.exe")?;
    if let Err(e) = std::fs::rename(new, exe) {
        let _ = std::fs::rename(&old, exe);
        return Err(e).context("не удалось поставить новый navo.exe, старый возвращён");
    }
    Ok(())
}

/// `rename` only: never write into the old file (see the module docs).
#[cfg(not(windows))]
fn swap(exe: &Path, new: &Path) -> anyhow::Result<()> {
    std::fs::rename(new, exe).context("не удалось заменить navo")
}

/// Delete `navo.old*.exe` left by an update (best effort: one may still run).
pub fn cleanup() {
    if !cfg!(windows) {
        return;
    }
    let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(OLD_PREFIX) && name.ends_with(".exe") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Keep "Installed apps" in Windows in step when the installer put navo here.
#[cfg(windows)]
fn update_uninstall_entry(exe: &Path, v: Version) {
    use std::process::{Command, Stdio};
    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\{6F3B2C1E-8A4D-4E7B-9F21-5C0D7A3E9B42}_is1";
    let Ok(out) =
        Command::new("reg").args(["query", KEY, "/v", "InstallLocation"]).stderr(Stdio::null()).output()
    else {
        return;
    };
    let listed = String::from_utf8_lossy(&out.stdout).to_lowercase();
    let here = exe.parent().map(|d| d.to_string_lossy().trim_end_matches('\\').to_lowercase());
    if !out.status.success() || !here.is_some_and(|d| listed.contains(&d)) {
        return;
    }
    for (name, value) in [("DisplayVersion", v.to_string()), ("DisplayName", format!("navo {v}"))] {
        let _ = Command::new("reg")
            .args(["add", KEY, "/v", name, "/t", "REG_SZ", "/d", &value, "/f"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// `navo update [--check]`.
pub async fn run(check_only: bool, force: bool) -> anyhow::Result<()> {
    cleanup();
    let cur = Version::current();
    println!("\n  navo {cur} · проверяю обновления…");
    let http = client(Duration::from_secs(600))?;
    let rel = latest(&http).await?;
    save_cache(rel.version);
    if rel.version <= cur && !force {
        println!("  У вас последняя версия.");
        return Ok(());
    }
    println!("  Вышла navo {}: {}", rel.version, rel.url);
    if check_only {
        println!("  Обновить: navo update");
        return Ok(());
    }
    let name = archive_name(rel.version)?;
    let exe = target_exe()?;
    let asset = rel.asset(&name)?;
    let sums = http
        .get(&rel.asset("SHA256SUMS.txt")?.browser_download_url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .context("не удалось скачать SHA256SUMS.txt")?
        .text()
        .await?;
    let want = listed_sha256(&sums, &name).with_context(|| format!("в SHA256SUMS.txt нет {name}"))?;
    let data = download(&http, asset).await?;
    if sha256_hex(&data) != want {
        bail!("контрольная сумма не совпала, обновление остановлено");
    }
    println!("  Контрольная сумма совпала.");
    install(&exe, &extract_binary(&data)?, rel.version)?;
    #[cfg(windows)]
    update_uninstall_entry(&exe, rel.version);
    println!("  Готово: navo обновлён до {}.", rel.version);
    println!("  Если navo сейчас открыт, перезапустите его.\n");
    Ok(())
}

// ------------------------------------------------------------ player check

fn cache_file() -> PathBuf {
    navo_core::paths::cache_dir().join("update-check.txt")
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// `"<unix seconds> <version>"` of the last check.
fn save_cache(v: Version) {
    let path = cache_file();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, format!("{} {v}", now_secs()));
}

fn parse_cache(s: &str, now: u64) -> Option<Version> {
    let (t, v) = s.trim().split_once(' ')?;
    let age = now.checked_sub(t.parse().ok()?)?;
    if age >= CHECK_EVERY.as_secs() {
        return None;
    }
    Version::parse(v)
}

/// The player's quiet check: the newer version, if there is one. The answer
/// is reused for 12 hours; any error just means "nothing to show".
pub async fn newer_version() -> Option<String> {
    let latest = match std::fs::read_to_string(cache_file()).ok().and_then(|s| parse_cache(&s, now_secs())) {
        Some(v) => v,
        None => {
            let v = latest(&client(Duration::from_secs(8)).ok()?).await.ok()?.version;
            save_cache(v);
            v
        }
    };
    (latest > Version::current()).then(|| latest.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(Version::parse("v0.2.3"), Some(Version(0, 2, 3)));
        assert_eq!(Version::parse("1.10.0-rc.1"), Some(Version(1, 10, 0)));
        assert_eq!(Version::parse("0.2"), None);
        assert_eq!(Version::parse("0.2.3.4"), None);
        assert!(Version(0, 10, 0) > Version(0, 9, 9));
        assert!(Version(1, 0, 0) > Version(0, 99, 99));
        assert_eq!(Version(0, 2, 3).to_string(), "0.2.3");
        let _ = Version::current();
    }

    #[test]
    fn archive_names() {
        let v = Version(0, 3, 0);
        let name = |os, arch| archive_name_for(v, os, arch).map_err(|e| e.to_string());
        assert_eq!(name("windows", "x86_64").as_deref(), Ok("navo-0.3.0-x86_64-pc-windows-msvc.zip"));
        assert_eq!(name("linux", "x86_64").as_deref(), Ok("navo-0.3.0-x86_64-unknown-linux-gnu.tar.gz"));
        assert_eq!(name("macos", "aarch64").as_deref(), Ok("navo-0.3.0-aarch64-apple-darwin.tar.gz"));
        assert_eq!(name("macos", "x86_64").as_deref(), Ok("navo-0.3.0-x86_64-apple-darwin.tar.gz"));
        assert!(name("linux", "aarch64").is_err());
        assert!(name("windows", "aarch64").is_err());
        assert!(name("freebsd", "x86_64").is_err());
        // every platform CI runs on has a build
        #[cfg(any(all(any(windows, target_os = "linux"), target_arch = "x86_64"), target_os = "macos"))]
        assert!(archive_name(v).is_ok());
    }

    #[test]
    fn checksums_list() {
        let sums = "AB12  navo-0.2.3-x86_64-pc-windows-msvc.zip\ncd34 *navo-setup-0.2.3-x64.exe\n";
        assert_eq!(listed_sha256(sums, "navo-0.2.3-x86_64-pc-windows-msvc.zip").as_deref(), Some("ab12"));
        assert_eq!(listed_sha256(sums, "navo-setup-0.2.3-x64.exe").as_deref(), Some("cd34"));
        assert_eq!(listed_sha256(sums, "navo-0.2.3-x86_64-unknown-linux-gnu.tar.gz"), None);
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn cache_expires() {
        let now = 1_000_000;
        assert_eq!(parse_cache("999000 0.2.3", now), Some(Version(0, 2, 3)));
        assert_eq!(parse_cache(&format!("{} 0.2.3", now - 13 * 3600), now), None);
        assert_eq!(parse_cache("garbage", now), None);
        assert_eq!(parse_cache("2000000 0.2.3", now), None);
    }

    /// An archive laid out like the release workflow builds it.
    #[cfg(not(windows))]
    #[test]
    fn finds_the_binary_in_the_tarball() {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        {
            let mut tar = tar::Builder::new(&mut gz);
            for (path, body) in [
                ("navo-0.2.3-x86_64-unknown-linux-gnu/README.md", &b"readme"[..]),
                ("navo-0.2.3-x86_64-unknown-linux-gnu/navo", &b"\x7fELF binary"[..]),
                ("navo-0.2.3-x86_64-unknown-linux-gnu/LICENSE", &b"mit"[..]),
            ] {
                let mut h = tar::Header::new_gnu();
                h.set_size(body.len() as u64);
                h.set_mode(0o755);
                h.set_cksum();
                tar.append_data(&mut h, path, body).unwrap();
            }
            tar.finish().unwrap();
        }
        let archive = gz.finish().unwrap();
        assert_eq!(extract_binary(&archive).unwrap(), b"\x7fELF binary");
        assert!(extract_binary(b"not an archive").is_err());
    }

    /// An archive laid out like `Compress-Archive` builds it.
    #[cfg(windows)]
    #[test]
    fn finds_the_binary_in_the_zip() {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, body) in [("README.md", &b"readme"[..]), ("navo.exe", &b"MZ binary"[..])] {
                zip.start_file(name, opts).unwrap();
                zip.write_all(body).unwrap();
            }
            zip.finish().unwrap();
        }
        assert_eq!(extract_binary(buf.get_ref()).unwrap(), b"MZ binary");
        assert!(extract_binary(b"not an archive").is_err());
    }

    #[test]
    fn development_builds_are_left_alone() {
        let root = std::env::temp_dir().join(format!("navo-update-test-{}", std::process::id()));
        let target = root.join("navo-target");
        for dir in ["debug", "x86_64-pc-windows-gnu/release"] {
            std::fs::create_dir_all(target.join(dir)).unwrap();
        }
        std::fs::create_dir_all(root.join("Programs/navo")).unwrap();
        std::fs::write(target.join("CACHEDIR.TAG"), "Signature: 8a477f597d28d172789f06886806bc55").unwrap();
        assert!(is_dev_build(&target.join("debug/navo")));
        assert!(is_dev_build(&target.join("x86_64-pc-windows-gnu/release/navo.exe")));
        assert!(!is_dev_build(&root.join("Programs/navo/navo.exe")));
        let _ = std::fs::remove_dir_all(root);
    }
}
