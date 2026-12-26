//! navo – a terminal music player for Yandex Music and Spotify.

mod doctor;
mod update;
mod wt;

use clap::{ArgAction, Parser, Subcommand};
use navo_core::config::{Config, Language};
use navo_core::{PlayerControl, Provider, ProviderKind};
use navo_core::{tr, trf};
use navo_tui::{AppContext, Scene, SvgOptions};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[derive(Parser)]
#[command(
    name = "navo",
    version = navo_core::VERSION,
    about = tr!(
        "Терминальный плеер для Яндекс Музыки и Spotify",
        "A terminal music player for Yandex Music and Spotify",
        "Yandex Music va Spotify uçun terminal pleyeri"
    ),
    disable_help_flag = true,
    disable_version_flag = true,
    disable_help_subcommand = true
)]
struct Cli {
    #[arg(long, help = tr!(
        "Запустить демо: вымышленная музыка, без аккаунтов и сети",
        "Start the demo: made-up music, no accounts, no network",
        "Demoni işga tuşiriş: öylab topilgan musiqa, akkaunt va tarmoqsiz"
    ))]
    demo: bool,

    #[arg(short = 'V', long, action = ArgAction::Version, help = tr!("Показать версию", "Show the version", "Versiyani körsatiş"))]
    version: Option<bool>,

    #[arg(short = 'h', long, action = ArgAction::Help, global = true, help = tr!("Показать справку", "Show help", "Yordamni körsatiş"))]
    help: Option<bool>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = tr!(
        "Проверить окружение: терминал, звук, сеть и аккаунты",
        "Check the setup: terminal, sound, network and accounts",
        "Muhitni tekşiriş: terminal, tovuş, tarmoq va akkauntlar"
    ))]
    Doctor,
    #[command(about = tr!(
        "Обновить navo до последней версии с GitHub",
        "Update navo to the latest version from GitHub",
        "navoni GitHubdagi eng sönggi versiyagaça yangilaş"
    ))]
    Update {
        #[arg(long, help = tr!(
            "Только проверить, есть ли новая версия",
            "Only check whether there is a new version",
            "Faqat yangi versiya bor-yöqligini tekşiriş"
        ))]
        check: bool,
        /// Поставить последнюю версию, даже если она не новее
        #[arg(long, hide = true)]
        force: bool,
    },
    #[command(about = tr!(
        "Выйти из аккаунта сервиса: yandex или spotify",
        "Sign out of a service: yandex or spotify",
        "Servis akkauntidan çiqiş: yandex yoki spotify"
    ))]
    Logout {
        #[arg(value_parser = parse_provider)]
        provider: ProviderKind,
    },
    #[command(about = tr!("Профиль navo в Windows Terminal", "The navo profile in Windows Terminal", "Windows Terminaldagi navo profili"))]
    TerminalProfile {
        #[command(subcommand)]
        action: ProfileAction,
    },
    #[command(about = tr!(
        "Сохранить снимок экрана демо в SVG",
        "Save a screenshot of the demo as SVG",
        "Demo ekranining rasmini SVG qilib saqlaş"
    ))]
    Screenshot {
        #[arg(long, value_parser = parse_scene, help = tr!(
            "Сцена: home, search, lyrics, now-playing, login, wave, queue, help, boot, settings",
            "Scene: home, search, lyrics, now-playing, login, wave, queue, help, boot, settings",
            "Sahna: home, search, lyrics, now-playing, login, wave, queue, help, boot, settings"
        ))]
        scene: Scene,
        #[arg(long, default_value_t = 120, help = tr!("Ширина в символах", "Width in characters", "Kenglik, belgilarda"))]
        width: u16,
        #[arg(long, default_value_t = 36, help = tr!("Высота в строках", "Height in lines", "Balandlik, qatorlarda"))]
        height: u16,
        #[arg(long, short, help = tr!("Куда сохранить файл .svg", "Where to save the .svg file", ".svg faylni qayerga saqlaş"))]
        out: PathBuf,
        #[arg(long, default_value = "neon", value_parser = parse_theme, help = tr!(
            "Тема: neon, calm, phosphor, amber, synthwave, paper, day или pastel",
            "Theme: neon, calm, phosphor, amber, synthwave, paper, day or pastel",
            "Mavzu: neon, calm, phosphor, amber, synthwave, paper, day yoki pastel"
        ))]
        theme: navo_core::config::UiTheme,
        #[arg(long, default_value = "comfortable", value_parser = parse_density, help = tr!(
            "Плотность списка: comfortable или compact",
            "List density: comfortable or compact",
            "Röyxat zichligi: comfortable yoki compact"
        ))]
        density: navo_core::config::Density,
        #[arg(long, value_parser = parse_language, help = tr!(
            "Язык интерфейса: ru, en или uz (по умолчанию из настроек)",
            "Interface language: ru, en or uz (default: from the settings)",
            "Interfeys tili: ru, en yoki uz (standart: sozlamalardan)"
        ))]
        lang: Option<Language>,
    },
    /// Проверить звук: найти трек в Яндекс Музыке и проиграть несколько секунд
    #[command(hide = true)]
    PlayTest {
        /// Что искать
        #[arg(default_value = "Ludovico Einaudi Nuvole Bianche")]
        query: String,
        /// Сколько секунд играть
        #[arg(long, default_value_t = 8)]
        secs: u64,
        /// Громкость 0..1
        #[arg(long, default_value_t = 0.25)]
        volume: f32,
    },
}

#[derive(Subcommand)]
enum ProfileAction {
    #[command(about = tr!(
        "Добавить профиль «navo» в Windows Terminal",
        "Add the “navo” profile to Windows Terminal",
        "Windows Terminalga «navo» profilini qöşiş"
    ))]
    Install,
    #[command(about = tr!("Убрать профиль", "Remove the profile", "Profilni olib taşlaş"))]
    Remove,
}

fn parse_scene(s: &str) -> Result<Scene, String> {
    s.parse()
}

fn parse_theme(s: &str) -> Result<navo_core::config::UiTheme, String> {
    s.parse()
}

fn parse_language(s: &str) -> Result<Language, String> {
    s.parse()
}

fn parse_density(s: &str) -> Result<navo_core::config::Density, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "comfortable" => Ok(navo_core::config::Density::Comfortable),
        "compact" => Ok(navo_core::config::Density::Compact),
        other => Err(trf!(
            "неизвестная плотность: {other}",
            "unknown density: {other}",
            "nomaʼlum zichlik: {other}"
        )),
    }
}

fn parse_provider(s: &str) -> Result<ProviderKind, String> {
    match s.parse()? {
        ProviderKind::Demo => {
            Err(tr!("демо не требует входа", "the demo needs no sign-in", "demo kirişni talab qilmaydi")
                .into())
        }
        p => Ok(p),
    }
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

pub(crate) fn engine_options(config: &Config) -> navo_audio::EngineOptions {
    navo_audio::EngineOptions { volume: config.volume.clamp(0.0, 1.0), ..Default::default() }
}

/// Real services: Yandex Music, Spotify, the audio engine and OS integration.
fn build_real_context(config: &Config) -> anyhow::Result<AppContext> {
    let mut providers: Vec<Arc<dyn Provider>> = Vec::new();
    match navo_yandex::YandexProvider::new(config) {
        Ok(p) => providers.push(p),
        Err(e) => tracing::warn!(error = %e, "yandex provider unavailable"),
    }
    match navo_spotify::SpotifyProvider::new(config) {
        Ok(p) => providers.push(p),
        Err(e) => tracing::warn!(error = %e, "spotify provider unavailable"),
    }
    if providers.is_empty() {
        anyhow::bail!(trf!(
            "ни один сервис не запустился, подробности в {}",
            "no service started, details in {}",
            "heç bir servis işga tuşmadi, tafsilotlar: {}",
            navo_core::paths::log_file().display()
        ));
    }

    let rt = tokio::runtime::Handle::current();
    let mut audio_device = None;
    let player: Arc<dyn PlayerControl> = match navo_audio::Engine::new(rt.clone(), engine_options(config)) {
        Ok(engine) => {
            audio_device = engine.output_device_name();
            tracing::info!(device = ?audio_device, "audio output ready");
            engine
        }
        Err(e) => {
            tracing::warn!(error = %e, "no audio output, using the silent engine");
            navo_audio::Engine::new_null(rt, engine_options(config))
        }
    };
    let platform = navo_platform::create(&config.integrations, navo_platform::AppIdentity::default());
    let http = reqwest::Client::builder()
        .user_agent(navo_core::USER_AGENT)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()?;
    let update_check: Option<navo_tui::UpdateCheck> =
        config.update_check.then(|| Box::pin(update::newer_version()) as navo_tui::UpdateCheck);
    Ok(AppContext { providers, player, platform, config: config.clone(), http, audio_device, update_check })
}

fn load_config() -> Config {
    match Config::load() {
        Ok(c) => c,
        Err(e) => {
            eprintln!(
                "{}",
                trf!(
                    "navo: не удалось прочитать настройки ({e}), использую значения по умолчанию",
                    "navo: could not read the settings ({e}), using the defaults",
                    "navo: sozlamalarni öqib bölmadi ({e}), standart qiymatlar işlatiladi"
                )
            );
            Config { language: navo_core::i18n::get(), ..Config::default() }
        }
    }
}

fn main() -> anyhow::Result<()> {
    // the interface language, for --help and the subcommands too; a broken
    // file is reported by load_config below
    navo_core::i18n::set(Config::load().map_or_else(|_| Language::system(), |c| c.language));
    let cli = Cli::parse();
    // The TUI with media keys on: on macOS the main thread must run the
    // AppKit loop for the media keys (see navo-platform), so the config is
    // read first and everything else moves to a second thread. Elsewhere, and
    // for every subcommand, this runs inline.
    let tui = cli.command.is_none() && !cli.demo;
    let config = tui.then(load_config);
    let want_app_loop = config.as_ref().is_some_and(|c| c.integrations.media_keys);
    navo_platform::run_on_main_thread(want_app_loop, move || {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
        rt.block_on(async_main(cli, config))
    })
}

async fn async_main(cli: Cli, config: Option<Config>) -> anyhow::Result<()> {
    match cli.command {
        Some(Command::Screenshot { scene, width, height, out, theme, density, lang }) => {
            if let Some(l) = lang {
                navo_core::i18n::set(l);
            }
            let w = width.clamp(20, 400);
            let h = height.clamp(8, 200);
            let opts = navo_tui::SnapshotOptions { theme, density, ..Default::default() };
            let buf = navo_tui::render_snapshot_with(scene, w, h, opts);
            let svg = navo_tui::buffer_to_svg(&buf, &SvgOptions::for_theme(theme));
            if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&out, svg)?;
            println!("{}", out.display());
            return Ok(());
        }
        Some(Command::Update { check, force }) => {
            init_logging();
            return update::run(check, force).await;
        }
        Some(Command::Doctor) => {
            init_logging();
            return doctor::run(&load_config()).await;
        }
        Some(Command::PlayTest { query, secs, volume }) => {
            init_logging();
            return doctor::play_test(&load_config(), &query, secs, volume).await;
        }
        Some(Command::Logout { provider }) => {
            init_logging();
            let config = load_config();
            let p: Arc<dyn Provider> = match provider {
                ProviderKind::Spotify => navo_spotify::SpotifyProvider::new(&config)?,
                _ => navo_yandex::YandexProvider::new(&config)?,
            };
            p.logout().await?;
            println!(
                "{}",
                trf!(
                    "navo: вышли из аккаунта «{}»",
                    "navo: signed out of {}",
                    "navo: {} akkauntidan çiqildi",
                    provider.name()
                )
            );
            return Ok(());
        }
        Some(Command::TerminalProfile { action }) => {
            if cfg!(target_os = "macos") {
                println!(
                    "{}",
                    tr!(
                        "navo: профиль нужен только для Windows Terminal. На macOS просто запускайте navo \
                     из iTerm2, Ghostty, kitty или WezTerm — они показывают обложки; Terminal.app тоже \
                     подойдёт, но без картинок.",
                        "navo: the profile is for Windows Terminal only. On macOS just run navo \
                     in iTerm2, Ghostty, kitty or WezTerm, which show covers; Terminal.app \
                     works too, without pictures.",
                        "navo: profil faqat Windows Terminal uçun kerak. macOSda navoni \
                     iTerm2, Ghostty, kitty yoki WezTermda işga tuşiring — ular muqovalarni körsatadi; Terminal.app \
                     ham yaraydi, lekin rasmlarsiz."
                    )
                );
                return Ok(());
            }
            match action {
                ProfileAction::Install => println!("{}", wt::install_profile()?.display()),
                ProfileAction::Remove => wt::remove_profile()?,
            }
            return Ok(());
        }
        None => {}
    }

    // Double-clicked on a system where conhost is the default: reopen in Windows Terminal.
    if wt::relaunch_in_terminal() {
        return Ok(());
    }

    init_logging();
    tracing::info!(version = navo_core::VERSION, "navo starting");
    update::cleanup();

    let ctx = if cli.demo {
        navo_tui::demo_context()
    } else {
        let config = config.unwrap_or_else(load_config);
        match build_real_context(&config) {
            Ok(ctx) => ctx,
            Err(e) => {
                tracing::error!(error = %e, "real services unavailable, starting demo");
                eprintln!(
                    "{}",
                    trf!(
                        "navo: {e} — запускаю демо",
                        "navo: {e} — starting the demo",
                        "navo: {e} — demo işga tuşirilmoqda"
                    )
                );
                std::thread::sleep(Duration::from_millis(1500));
                navo_tui::demo_context()
            }
        }
    };
    let result = navo_tui::run(ctx).await;
    match &result {
        Ok(()) => tracing::info!("navo exiting normally"),
        Err(e) => tracing::error!(error = %e, chain = ?e, "navo exiting with an error"),
    }
    result
}
