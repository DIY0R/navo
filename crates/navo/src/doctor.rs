//! `navo doctor`: a quick look at everything navo depends on.

use anyhow::Context;
use navo_core::config::Config;
use navo_core::{AuthState, PlayerControl, Provider};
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
    problems: usize,
}

impl Out {
    fn new() -> Self {
        let color = std::env::var_os("NO_COLOR").is_none()
            && (std::env::var_os("WT_SESSION").is_some() || std::env::var_os("TERM").is_some());
        Self { color, problems: 0 }
    }
    fn paint(&self, rgb: (u8, u8, u8), s: &str) -> String {
        if self.color { format!("\x1b[38;2;{};{};{}m{s}\x1b[0m", rgb.0, rgb.1, rgb.2) } else { s.to_string() }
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

    o.head("Терминал");
    if std::env::var_os("WT_SESSION").is_some() {
        o.ok("Windows Terminal: обложки в полном качестве");
    } else if cfg!(windows) {
        o.warn("Это не Windows Terminal: обложки будут нарисованы блоками");
        o.note("Поставьте Windows Terminal 1.22+ или запустите navo из его профиля «navo»");
    } else {
        o.ok(format!("TERM={}", std::env::var("TERM").unwrap_or_else(|_| "—".into())));
    }
    if cfg!(windows) {
        if crate::wt::profile_installed() {
            o.ok("Профиль «navo» в Windows Terminal установлен");
        } else {
            o.note("Профиль для Windows Terminal: navo terminal-profile install");
        }
    }

    o.head("Версия");
    let http = reqwest::Client::builder()
        .user_agent(navo_core::USER_AGENT)
        .timeout(std::time::Duration::from_secs(10))
        .build()?;
    match crate::update::latest(&http).await {
        Ok(r) if r.version > crate::update::Version::current() => {
            o.warn(format!("Вышла navo {}: обновить командой navo update", r.version));
        }
        Ok(_) => o.ok(format!("navo {} — последняя версия", navo_core::VERSION)),
        Err(e) => o.note(format!("Не удалось проверить обновления: {e}")),
    }

    o.head("Файлы");
    o.ok(format!("Настройки  {}", navo_core::paths::config_file().display()));
    o.ok(format!("Журнал     {}", navo_core::paths::log_file().display()));

    o.head("Звук");
    match navo_audio::Engine::new(tokio::runtime::Handle::current(), crate::engine_options(config)) {
        Ok(engine) => match engine.output_device_name() {
            Some(name) => o.ok(format!("Вывод: {name}")),
            None => o.warn("Устройство вывода не найдено: navo будет играть беззвучно"),
        },
        Err(e) => o.bad(format!("Звук не запустился: {e}")),
    }

    o.head("Сеть");
    let http = reqwest::Client::builder()
        .user_agent(navo_core::USER_AGENT)
        .timeout(Duration::from_secs(8))
        .build()?;
    for (name, url) in [
        ("Яндекс Музыка", "https://api.music.yandex.net/"),
        ("Spotify", "https://api.spotify.com/v1/"),
        ("LRCLIB", "https://lrclib.net/"),
    ] {
        match http.get(url).send().await {
            Ok(_) => o.ok(format!("{name} доступен")),
            Err(e) => o.bad(format!("{name} недоступен: {e}")),
        }
    }

    o.head("Аккаунты");
    match navo_yandex::YandexProvider::new(config) {
        Ok(p) => describe(&mut o, "Яндекс Музыка", p.auth_state().await),
        Err(e) => o.bad(format!("Яндекс Музыка: {e}")),
    }
    match navo_spotify::SpotifyProvider::new(config) {
        Ok(p) => {
            describe(&mut o, "Spotify", p.auth_state().await);
            use navo_spotify::SoloistStatus as S;
            if config.spotify.engine == navo_core::config::SpotifyEngine::Soloist {
                match p.soloist_status() {
                    S::Missing { download_page } => {
                        o.warn("Spotify Soloist не найден");
                        o.note(format!("Скачайте его: {download_page}"));
                    }
                    S::NeedsKey { .. } => {
                        o.warn("Spotify Soloist найден, но нет ключа — войдите в Spotify в navo")
                    }
                    S::Found { path } | S::Ready { path, .. } | S::NotPaired { path, .. } => {
                        o.ok(format!("Spotify Soloist: {}", path.display()))
                    }
                    S::Failed { message, .. } => o.bad(format!("Spotify Soloist: {message}")),
                }
            } else {
                o.ok("Spotify: режим пульта для приложения Spotify");
            }
        }
        Err(e) => o.bad(format!("Spotify: {e}")),
    }

    println!();
    if o.problems == 0 {
        println!("  {}\n", o.paint((110, 131, 255), "Всё в порядке."));
    } else {
        println!("  Замечаний: {}\n", o.problems);
    }
    Ok(())
}

fn describe(o: &mut Out, name: &str, state: AuthState) {
    match state {
        AuthState::LoggedIn(p) => {
            let plan = p.subscription.map(|s| format!(" · {s}")).unwrap_or_default();
            o.ok(format!("{name}: {}{plan}", p.display_name));
        }
        AuthState::LoggedOut => o.warn(format!("{name}: вход не выполнен — откройте navo и нажмите L")),
        AuthState::NeedsSetup { message } => o.warn(format!("{name}: {message}")),
    }
}
