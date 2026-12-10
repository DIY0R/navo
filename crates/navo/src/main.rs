//! navo – a terminal music player for Yandex Music and Spotify.

use clap::{ArgAction, Parser, Subcommand};
use navo_core::config::Config;
use navo_tui::{AppContext, Scene, SvgOptions};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "navo",
    version = navo_core::VERSION,
    about = "Терминальный плеер для Яндекс Музыки и Spotify",
    disable_help_flag = true,
    disable_version_flag = true,
    disable_help_subcommand = true
)]
struct Cli {
    /// Запустить демо: вымышленная музыка, без аккаунтов и сети
    #[arg(long)]
    demo: bool,

    /// Показать версию
    #[arg(short = 'V', long, action = ArgAction::Version)]
    version: Option<bool>,

    /// Показать справку
    #[arg(short = 'h', long, action = ArgAction::Help, global = true)]
    help: Option<bool>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Сохранить снимок экрана демо в SVG
    Screenshot {
        /// Сцена: home, search, lyrics, now-playing, login, wave, queue, help
        #[arg(long, value_parser = parse_scene)]
        scene: Scene,
        /// Ширина в символах
        #[arg(long, default_value_t = 120)]
        width: u16,
        /// Высота в строках
        #[arg(long, default_value_t = 36)]
        height: u16,
        /// Куда сохранить файл .svg
        #[arg(long, short)]
        out: PathBuf,
    },
}

fn parse_scene(s: &str) -> Result<Scene, String> {
    s.parse()
}

fn init_logging() {
    let path = navo_core::paths::log_file();
    // keep the log from growing forever
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 8 * 1024 * 1024) {
        let _ = std::fs::remove_file(&path);
    }
    let Ok(file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) else { return };
    let filter = tracing_subscriber::EnvFilter::try_from_env("NAVO_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(std::sync::Mutex::new(file))
        .try_init();
}

// ============================================================================
// Wiring of the real services. The lead fills this in once navo-yandex,
// navo-spotify, navo-audio and navo-platform are merged.
// ============================================================================
fn build_real_context(config: &Config) -> anyhow::Result<AppContext> {
    let _ = config;
    anyhow::bail!("not wired yet")
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    init_logging();
    tracing::info!(version = navo_core::VERSION, "navo starting");

    if let Some(Command::Screenshot { scene, width, height, out }) = cli.command {
        let w = width.clamp(20, 400);
        let h = height.clamp(8, 200);
        let buf = navo_tui::render_snapshot(scene, w, h);
        let svg = navo_tui::buffer_to_svg(&buf, &SvgOptions::default());
        if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&out, svg)?;
        println!("{}", out.display());
        return Ok(());
    }

    let ctx = if cli.demo {
        navo_tui::demo_context()
    } else {
        let config = match Config::load() {
            Ok(c) => c,
            Err(e) => {
                eprintln!("navo: не удалось прочитать настройки ({e}), использую значения по умолчанию");
                Config::default()
            }
        };
        match build_real_context(&config) {
            Ok(ctx) => ctx,
            Err(e) => {
                tracing::warn!(error = %e, "real services unavailable, starting demo");
                eprintln!("navo: сервисы ещё не подключены — запускаю демо");
                std::thread::sleep(std::time::Duration::from_millis(1200));
                navo_tui::demo_context()
            }
        }
    };
    navo_tui::run(ctx).await
}
