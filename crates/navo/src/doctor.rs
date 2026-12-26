//! `navo doctor`: a quick look at everything navo depends on.

use anyhow::Context;
use navo_core::config::Config;
use navo_core::{AuthState, PlayerControl, Provider};
use navo_core::{tr, trf};
use std::time::{Duration, Instant};

/// Hidden `navo play-test`: search Yandex Music, open the first playable track
/// (a 30 s preview without login) and play it through the real engine,
/// printing what the engine reports.
pub async fn play_test(config: &Config, query: &str, secs: u64, volume: f32) -> anyhow::Result<()> {
    let ya = navo_yandex::YandexProvider::new(config)?;
    let found = ya.search(query).await?;
    let track = found.tracks.into_iter().find(|t| t.available).context("ничего не нашлось")?;
    println!("Трек: {} — {}", track.artist_line(), track.full_title());
    let source = ya.open(&track, config.quality).await?;
    println!("Источник: {source:?}");
    let opts = navo_audio::EngineOptions { volume: volume.clamp(0.0, 1.0), ..Default::default() };
    let engine = navo_audio::Engine::new(tokio::runtime::Handle::current(), opts)?;
    println!("Вывод: {}", engine.output_device_name().unwrap_or_else(|| "—".into()));
    let mut events = engine.subscribe();
    engine.load(source, Some(track.duration()), true);
    let start = Instant::now();
    let mut bands = vec![0.0f32; 32];
    let mut peak = 0.0f32;
    let mut max_pos = Duration::ZERO;
    while start.elapsed() < Duration::from_secs(secs) {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let s = engine.snapshot();
        engine.spectrum(&mut bands);
        let level = bands.iter().copied().fold(0.0f32, f32::max);
        peak = peak.max(level);
        max_pos = max_pos.max(s.position);
        let bars: String = bands
            .iter()
            .map(|b| [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'][(b.clamp(0.0, 1.0) * 8.0) as usize])
            .collect();
        println!(
            "{:<8} {:>5.1} с  буфер {:>3.0} %  {}  {bars}",
            format!("{:?}", s.state),
            s.position.as_secs_f32(),
            s.buffered * 100.0,
            s.info.as_ref().map(|i| i.codec.as_str()).unwrap_or("—"),
        );
        while let Ok(ev) = events.try_recv() {
            println!("  событие: {ev:?}");
        }
    }
    engine.stop();
    let ok = peak > 0.05 && max_pos > Duration::from_secs(2);
    println!(
        "{}",
        if ok {
            "Звук идёт: позиция растёт, спектр живой."
        } else {
            "Похоже, звук не пошёл."
        }
    );
    if !ok {
        anyhow::bail!("play-test failed");
    }
    Ok(())
}

struct Out {
    color: bool,
    caps: navo_tui::TermCaps,
    problems: usize,
}

impl Out {
    fn new() -> Self {
        let color = std::env::var_os("NO_COLOR").is_none()
            && (std::env::var_os("WT_SESSION").is_some() || std::env::var_os("TERM").is_some());
        Self { color, caps: navo_tui::TermCaps::detect(), problems: 0 }
    }
    fn paint(&self, rgb: (u8, u8, u8), s: &str) -> String {
        if !self.color {
            s.to_string()
        } else if self.caps.truecolor {
            format!("\x1b[38;2;{};{};{}m{s}\x1b[0m", rgb.0, rgb.1, rgb.2)
        } else {
            let i = navo_tui::theme::xterm256(navo_tui::theme::Rgb(rgb.0, rgb.1, rgb.2));
            format!("\x1b[38;5;{i}m{s}\x1b[0m")
        }
    }
    fn head(&self, s: &str) {
        println!("\n  {}", self.paint((155, 161, 174), s));
    }
    fn ok(&self, s: impl AsRef<str>) {
        println!("  {} {}", self.paint((110, 131, 255), "✓"), s.as_ref());
    }
    fn warn(&mut self, s: impl AsRef<str>) {
        self.problems += 1;
        println!("  {} {}", self.paint((232, 196, 104), "!"), s.as_ref());
    }
    fn bad(&mut self, s: impl AsRef<str>) {
        self.problems += 1;
        println!("  {} {}", self.paint((240, 101, 122), "✕"), s.as_ref());
    }
    fn note(&self, s: impl AsRef<str>) {
        println!("    {}", self.paint((107, 113, 128), s.as_ref()));
    }
}

pub async fn run(config: &Config) -> anyhow::Result<()> {
    let mut o = Out::new();
    println!(
        "\n  navo {}  {}",
        navo_core::VERSION,
        o.paint((107, 113, 128), &format!("{} · {}", std::env::consts::OS, std::env::consts::ARCH))
    );

    o.head(tr!("Терминал", "Terminal", "Terminal"));
    if cfg!(target_os = "macos") {
        terminal_macos(&mut o);
    } else if std::env::var_os("WT_SESSION").is_some() {
        o.ok(tr!(
            "Windows Terminal: обложки в полном качестве",
            "Windows Terminal: covers in full quality",
            "Windows Terminal: muqovalar töliq sifatda"
        ));
    } else if cfg!(windows) {
        // Windows Terminal as the default terminal sets no WT_SESSION: ask it
        match navo_tui::probe_image_protocol() {
            Some(proto) => o.ok(trf!(
                "Терминал понимает {proto}: обложки в полном качестве",
                "The terminal speaks {proto}: covers in full quality",
                "Terminal {proto} ni tuşunadi: muqovalar töliq sifatda"
            )),
            None => {
                o.warn(tr!(
                    "Терминал не понимает Sixel: обложки будут нарисованы блоками",
                    "The terminal does not speak Sixel: covers will be drawn with blocks",
                    "Terminal Sixelni tuşunmaydi: muqovalar bloklar bilan çiziladi"
                ));
                o.note(tr!(
                    "Поставьте Windows Terminal 1.22+ или запустите navo из его профиля «navo»",
                    "Install Windows Terminal 1.22+ or start navo from its “navo” profile",
                    "Windows Terminal 1.22+ ni örnating yoki navoni uning «navo» profilidan işga tuşiring"
                ));
            }
        }
    } else {
        o.ok(format!("TERM={}", std::env::var("TERM").unwrap_or_else(|_| "—".into())));
    }
    if cfg!(windows) {
        if crate::wt::profile_installed() {
            o.ok(tr!(
                "Профиль «navo» в Windows Terminal установлен",
                "The “navo” profile is installed in Windows Terminal",
                "Windows Terminalda «navo» profili örnatilgan"
            ));
        } else {
            o.note(tr!(
                "Профиль для Windows Terminal: navo terminal-profile install",
                "A Windows Terminal profile: navo terminal-profile install",
                "Windows Terminal uçun profil: navo terminal-profile install"
            ));
        }
    }

    o.head(tr!("Версия", "Version", "Versiya"));
    let http = reqwest::Client::builder()
        .user_agent(navo_core::USER_AGENT)
        .timeout(std::time::Duration::from_secs(10))
        .build()?;
    match crate::update::latest(&http).await {
        Ok(r) if r.version > crate::update::Version::current() => {
            o.warn(trf!(
                "Вышла navo {}: обновить командой navo update",
                "navo {} is out: update with navo update",
                "navo {} çiqdi: navo update buyruği bilan yangilang",
                r.version
            ));
        }
        Ok(_) => o.ok(trf!(
            "navo {} — последняя версия",
            "navo {} is the latest version",
            "navo {} — eng sönggi versiya",
            navo_core::VERSION
        )),
        Err(e) => o.note(trf!(
            "Не удалось проверить обновления: {e}",
            "Could not check for updates: {e}",
            "Yangilanişlarni tekşirib bölmadi: {e}"
        )),
    }

    o.head(tr!("Файлы", "Files", "Fayllar"));
    o.ok(trf!("Настройки  {}", "Settings  {}", "Sozlamalar  {}", navo_core::paths::config_file().display()));
    o.ok(trf!("Журнал     {}", "Log       {}", "Jurnal      {}", navo_core::paths::log_file().display()));

    o.head(tr!("Звук", "Sound", "Tovuş"));
    match navo_audio::Engine::new(tokio::runtime::Handle::current(), crate::engine_options(config)) {
        Ok(engine) => match engine.output_device_name() {
            Some(name) => o.ok(trf!("Вывод: {name}", "Output: {name}", "Çiqiş: {name}")),
            None => o.warn(tr!(
                "Устройство вывода не найдено: navo будет играть беззвучно",
                "No output device: navo will play silently",
                "Çiqiş qurilmasi topilmadi: navo ovozsiz ijro etadi"
            )),
        },
        Err(e) => {
            o.bad(trf!("Звук не запустился: {e}", "Sound did not start: {e}", "Tovuş işga tuşmadi: {e}"))
        }
    }
    if cfg!(target_os = "macos") {
        integrations_macos(&mut o, config);
    }

    o.head(tr!("Сеть", "Network", "Tarmoq"));
    let http = reqwest::Client::builder()
        .user_agent(navo_core::USER_AGENT)
        .timeout(Duration::from_secs(8))
        .build()?;
    for (name, url) in [
        (tr!("Яндекс Музыка", "Yandex Music", "Yandex Music"), "https://api.music.yandex.net/"),
        ("Spotify", "https://api.spotify.com/v1/"),
        ("LRCLIB", "https://lrclib.net/"),
    ] {
        match http.get(url).send().await {
            Ok(_) => o.ok(trf!("{name} доступен", "{name} is reachable", "{name} mavjud")),
            Err(e) => {
                o.bad(trf!("{name} недоступен: {e}", "{name} is unreachable: {e}", "{name} mavjud emas: {e}"))
            }
        }
    }

    o.head(tr!("Аккаунты", "Accounts", "Akkauntlar"));
    match navo_yandex::YandexProvider::new(config) {
        Ok(p) => describe(&mut o, tr!("Яндекс Музыка", "Yandex Music", "Yandex Music"), p.auth_state().await),
        Err(e) => o.bad(trf!("Яндекс Музыка: {e}", "Yandex Music: {e}", "Yandex Music: {e}")),
    }
    match navo_spotify::SpotifyProvider::new(config) {
        Ok(p) => {
            describe(&mut o, "Spotify", p.auth_state().await);
            use navo_spotify::SoloistStatus as S;
            if config.spotify.engine == navo_core::config::SpotifyEngine::Soloist {
                match p.soloist_status() {
                    S::Missing { download_page } => {
                        o.warn(tr!(
                            "Spotify Soloist не найден",
                            "Spotify Soloist not found",
                            "Spotify Soloist topilmadi"
                        ));
                        match navo_spotify::soloist::process::platform_note() {
                            Some(note) => o.note(note),
                            None => o.note(trf!(
                                "Скачайте его: {download_page}",
                                "Download it: {download_page}",
                                "Uni yuklab oling: {download_page}"
                            )),
                        }
                    }
                    S::NeedsKey { .. } => o.warn(tr!(
                        "Spotify Soloist найден, но нет ключа — войдите в Spotify в navo",
                        "Spotify Soloist found, but no key — sign in to Spotify in navo",
                        "Spotify Soloist topildi, lekin kalit yöq — navoda Spotifyga kiring"
                    )),
                    S::Found { path } | S::Ready { path, .. } | S::NotPaired { path, .. } => {
                        o.ok(format!("Spotify Soloist: {}", path.display()))
                    }
                    S::Failed { message, .. } => o.bad(format!("Spotify Soloist: {message}")),
                }
            } else {
                o.ok(tr!(
                    "Spotify: режим пульта для приложения Spotify",
                    "Spotify: remote mode for the Spotify app",
                    "Spotify: Spotify ilovasi uçun pult rejimi"
                ));
            }
        }
        Err(e) => o.bad(format!("Spotify: {e}")),
    }

    println!();
    if o.problems == 0 {
        println!("  {}\n", o.paint((110, 131, 255), tr!("Всё в порядке.", "All good.", "Hammasi joyida.")));
    } else {
        println!("{}", trf!("  Замечаний: {}\n", "  Issues: {}\n", "  Muammolar: {}\n", o.problems));
    }
    Ok(())
}

/// macOS: which terminal, how many colours, which image protocol.
fn terminal_macos(o: &mut Out) {
    use navo_tui::{ImageHint, TermProgram};
    let caps = o.caps;
    let name = caps.program.name();
    match caps.images {
        ImageHint::Kitty => o.ok(trf!(
            "{name}: обложки через kitty graphics",
            "{name}: covers through kitty graphics",
            "{name}: muqovalar kitty graphics orqali"
        )),
        ImageHint::Iterm2 => o.ok(trf!(
            "{name}: обложки через iTerm2 inline images",
            "{name}: covers through iTerm2 inline images",
            "{name}: muqovalar iTerm2 inline images orqali"
        )),
        ImageHint::Sixel => o.ok(trf!(
            "{name}: обложки через Sixel",
            "{name}: covers through Sixel",
            "{name}: muqovalar Sixel orqali"
        )),
        ImageHint::None if caps.program == TermProgram::AppleTerminal => {
            o.warn(tr!(
                "Terminal.app: картинок нет, обложки будут нарисованы блоками",
                "Terminal.app: no pictures, covers will be drawn with blocks",
                "Terminal.app: rasmlar yöq, muqovalar bloklar bilan çiziladi"
            ));
            o.note(tr!(
                "Полные обложки: iTerm2, Ghostty, kitty или WezTerm",
                "Full covers: iTerm2, Ghostty, kitty or WezTerm",
                "Töliq muqovalar: iTerm2, Ghostty, kitty yoki WezTerm"
            ));
        }
        ImageHint::None => o.warn(trf!(
            "{name}: картинок нет, обложки будут нарисованы блоками",
            "{name}: no pictures, covers will be drawn with blocks",
            "{name}: rasmlar yöq, muqovalar bloklar bilan çiziladi"
        )),
        ImageHint::Unknown => {
            o.ok(trf!(
                "{name}: протокол картинок уточняется при запуске (TERM={})",
                "{name}: the picture protocol is checked at start-up (TERM={})",
                "{name}: rasm protokoli işga tuşganda aniqlanadi (TERM={})",
                std::env::var("TERM").unwrap_or_else(|_| "—".into())
            ));
        }
    }
    if caps.truecolor {
        o.ok(tr!("Цвет: 24 бита", "Colour: 24 bits", "Rang: 24 bit"));
    } else {
        o.warn(tr!(
            "Цвет: 256 цветов — темы будут приближены к палитре xterm",
            "Colour: 256 colours — themes will be mapped to the xterm palette",
            "Rang: 256 rang — mavzular xterm palitrasiga yaqinlaştiriladi"
        ));
        if caps.program == TermProgram::AppleTerminal {
            o.note(tr!(
                "Terminal.app получил 24-битный цвет только в macOS 26; раньше — iTerm2 или Ghostty",
                "Terminal.app got 24-bit colour only in macOS 26; before that, iTerm2 or Ghostty",
                "Terminal.app 24 bitli rangni faqat macOS 26 da oldi; undan oldin — iTerm2 yoki Ghostty"
            ));
        }
    }
    if caps.program == TermProgram::AppleTerminal {
        o.note(tr!(
            "Клавиши: Option как Meta не нужен, Cmd не используется; PgUp/PgDn — ctrl+d / ctrl+u",
            "Keys: Option as Meta is not needed, Cmd is not used; PgUp/PgDn — ctrl+d / ctrl+u",
            "Tugmalar: Option Meta sifatida kerak emas, Cmd işlatilmaydi; PgUp/PgDn — ctrl+d / ctrl+u"
        ));
    }
}

/// macOS: media keys / Control Center and notifications, as configured.
fn integrations_macos(o: &mut Out, config: &Config) {
    o.head(tr!("Интеграции", "Integrations", "Integratsiyalar"));
    if config.integrations.media_keys {
        o.ok(tr!(
            "Медиаклавиши и Пункт управления: включены (Now Playing, MPRemoteCommandCenter)",
            "Media keys and Control Center: on (Now Playing, MPRemoteCommandCenter)",
            "Media tugmalar va Control Center: yoniq (Now Playing, MPRemoteCommandCenter)"
        ));
        if std::env::var_os("SSH_TTY").is_some() || std::env::var_os("SSH_CONNECTION").is_some() {
            o.note(tr!(
                "В сеансе SSH медиаклавиши недоступны: нет оконного сервера",
                "Media keys do not work over SSH: there is no window server",
                "SSH seansida media tugmalar işlamaydi: oyna serveri yöq"
            ));
        }
    } else {
        o.note(tr!(
            "Медиаклавиши выключены: integrations.media_keys = false",
            "Media keys off: integrations.media_keys = false",
            "Media tugmalar öçiq: integrations.media_keys = false"
        ));
    }
    if config.integrations.notifications {
        o.ok(tr!(
            "Уведомления о треке: через osascript",
            "Track notifications: through osascript",
            "Trek bildirişlari: osascript orqali"
        ));
        o.note(tr!("Разрешите уведомления для «Редактора скриптов» (Script Editor) в Системных настройках → Уведомления", "Allow notifications for Script Editor in System Settings → Notifications", "System Settings → Notifications bölimida Script Editor uçun bildirişlarga ruxsat bering"));
    } else {
        o.note(tr!(
            "Уведомления выключены: integrations.notifications = false",
            "Notifications off: integrations.notifications = false",
            "Bildirişlar öçiq: integrations.notifications = false"
        ));
    }
}

fn describe(o: &mut Out, name: &str, state: AuthState) {
    match state {
        AuthState::LoggedIn(p) => {
            let plan = p.subscription.map(|s| format!(" · {s}")).unwrap_or_default();
            o.ok(format!("{name}: {}{plan}", p.display_name));
        }
        AuthState::LoggedOut => o.warn(trf!(
            "{name}: вход не выполнен — откройте navo и нажмите L",
            "{name}: not signed in — open navo and press L",
            "{name}: kiriş qilinmagan — navoni oçing va L ni bosing"
        )),
        AuthState::NeedsSetup { message } => o.warn(format!("{name}: {message}")),
    }
}
