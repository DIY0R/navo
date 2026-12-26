//! Terminal setup/teardown and the event loop.

use crate::AppContext;
use crate::app::{App, AppEvent, ArtKind};
use crate::term::TermCaps;
use navo_core::trf;
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
};
use ratatui::crossterm::terminal::{
    BeginSynchronizedUpdate, EndSynchronizedUpdate, EnterAlternateScreen, LeaveAlternateScreen,
    disable_raw_mode, enable_raw_mode,
};
use ratatui::crossterm::{cursor, execute, queue};
use std::io::{Stdout, Write, stdout};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;

static ACTIVE: AtomicBool = AtomicBool::new(false);
/// The thread that owns the terminal (on macOS it is not the process's main
/// thread: that one runs the AppKit loop for the media keys).
static UI_THREAD: OnceLock<std::thread::ThreadId> = OnceLock::new();

/// Frame rate while nothing moves on screen.
const IDLE_FPS: f64 = 3.0;

/// Put the terminal back. Idempotent; safe to call from the panic hook.
fn restore() {
    if ACTIVE.swap(false, Ordering::SeqCst) {
        let mut out = stdout();
        let _ = execute!(
            out,
            EndSynchronizedUpdate,
            DisableMouseCapture,
            DisableBracketedPaste,
            LeaveAlternateScreen,
            cursor::Show
        );
        let _ = disable_raw_mode();
    }
}

struct Guard;

impl Drop for Guard {
    fn drop(&mut self) {
        restore();
    }
}

/// Text of a panic report: message, location, thread and a captured backtrace.
fn panic_report(info: &std::panic::PanicHookInfo<'_>, backtrace: &std::backtrace::Backtrace) -> String {
    let msg = info
        .payload()
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "<non-string panic payload>".to_owned());
    let location = info.location().map(|l| l.to_string()).unwrap_or_else(|| "<unknown>".to_owned());
    let thread = std::thread::current().name().unwrap_or("<unnamed>").to_owned();
    format!("panic in thread '{thread}' at {location}: {msg}\nbacktrace:\n{backtrace}")
}

/// Panic hook: put the terminal back first (UI thread only, see below) (so the message is readable and
/// the window is usable), then leave a trace — through `tracing` and, in case
/// the tracing writer is already gone, appended to `navo.log` directly — and a
/// short line on stderr. The previous hook is not chained: it would print the
/// full report onto the terminal a second time.
fn install_panic_hook() {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::panic::set_hook(Box::new(|info| {
        // Panics on tokio workers / the blocking pool are caught by tokio (a
        // failed Sixel encode just yields no image) and the UI keeps running:
        // only the UI thread's panic ends the app, so only then is the
        // terminal restored and stderr touched.
        let ui_thread = UI_THREAD.get() == Some(&std::thread::current().id());
        if ui_thread {
            restore();
        }
        let bt = std::backtrace::Backtrace::force_capture();
        let report = panic_report(info, &bt);
        tracing::error!("{report}");
        let path = navo_core::paths::log_file();
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or_default();
            let _ =
                writeln!(f, "=== navo {} crashed (unix time {ts}) ===\n{report}\n===", navo_core::VERSION);
            let _ = f.flush();
        }
        if ui_thread {
            let loc = info.location().map(|l| l.to_string()).unwrap_or_default();
            // the terminal is restored at this point, so stderr is safe to use
            eprintln!(
                "{}",
                trf!(
                    "navo: аварийное завершение ({loc}), подробности в {}",
                    "navo: crashed ({loc}), details in {}",
                    "navo: favqulodda yakunlandi ({loc}), tafsilotlar: {}",
                    path.display()
                )
            );
        }
    }));
}

fn setup() -> anyhow::Result<(Terminal<CrosstermBackend<Stdout>>, Guard)> {
    install_panic_hook();
    enable_raw_mode()?;
    ACTIVE.store(true, Ordering::SeqCst);
    let guard = Guard;
    execute!(stdout(), EnterAlternateScreen, EnableMouseCapture, EnableBracketedPaste, cursor::Hide)?;
    let mut term = Terminal::new(CrosstermBackend::new(stdout()))?;
    term.clear()?;
    Ok((term, guard))
}

/// Build the image picker: ask the terminal which protocol it speaks (Sixel,
/// kitty graphics, iTerm2 inline images). Windows Terminal sometimes misses the
/// query's deadline through ConPTY, so with `WT_SESSION` set we force Sixel;
/// `ui.art = "sixel"` forces Sixel when the query found nothing.
///
/// Without `WT_SESSION` on Windows (Windows Terminal as the default terminal,
/// see `auto_images`) the answer is all we have, so the deadline is longer.
fn make_picker(forced: bool) -> Option<ratatui_image::picker::Picker> {
    use ratatui_image::picker::{Picker, ProtocolType, cap_parser::QueryStdioOptions};
    let in_wt = std::env::var_os("WT_SESSION").is_some();
    let timeout_ms = if cfg!(windows) && !in_wt { 600 } else { 300 };
    let opts = QueryStdioOptions { timeout_ms, ..Default::default() };
    let mut picker = match Picker::from_query_stdio_with_options(opts) {
        Ok(p) => p,
        Err(e) => {
            tracing::debug!(error = %e, "terminal query failed");
            Picker::halfblocks()
        }
    };
    tracing::info!(protocol = ?picker.protocol_type(), font = ?picker.font_size(), in_wt, "image picker");
    if in_wt || (forced && picker.protocol_type() == ProtocolType::Halfblocks) {
        picker.set_protocol_type(ProtocolType::Sixel);
    }
    (picker.protocol_type() != ProtocolType::Halfblocks).then_some(picker)
}

/// Ask the terminal which image protocol it speaks, for `navo doctor`.
/// `None` when it answered without one, did not answer, or stdin/stdout is not
/// a terminal (the query would end up in a pipe).
pub fn probe_image_protocol() -> Option<&'static str> {
    use ratatui_image::picker::{Picker, ProtocolType, cap_parser::QueryStdioOptions};
    use std::io::IsTerminal;
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return None;
    }
    let opts = QueryStdioOptions { timeout_ms: 600, ..Default::default() };
    let picker = Picker::from_query_stdio_with_options(opts).ok()?;
    match picker.protocol_type() {
        ProtocolType::Sixel => Some("Sixel"),
        ProtocolType::Kitty => Some("kitty graphics"),
        ProtocolType::Iterm2 => Some("iTerm2 inline images"),
        ProtocolType::Halfblocks => None,
    }
}

pub async fn run(ctx: AppContext) -> anyhow::Result<()> {
    let (tx, mut rx) = mpsc::unbounded_channel::<AppEvent>();
    let AppContext { providers, player, platform, config, http, audio_device, update_check } = ctx;
    navo_core::i18n::set(config.language);
    player.set_volume(config.volume);
    let forced_sixel = config.ui.art == navo_core::config::ArtMode::Sixel;
    let mut app = App::new(providers, player.clone(), platform.clone(), config, Some(http), Some(tx.clone()));
    app.audio_device = audio_device;
    app.term = TermCaps::detect();
    let quantize = app.term.quantize();
    tracing::info!(caps = ?app.term, "terminal");

    let _ = UI_THREAD.set(std::thread::current().id());
    let (mut term, guard) = setup()?;
    if app.art == ArtKind::Sixel {
        app.picker = make_picker(forced_sixel);
        if app.picker.is_none() {
            app.art = ArtKind::Blocks;
        }
    }

    // terminal input on its own thread (crossterm reads block)
    let itx = tx.clone();
    std::thread::Builder::new().name("navo-input".into()).spawn(move || {
        loop {
            match event::poll(Duration::from_millis(200)) {
                Ok(true) => match event::read() {
                    Ok(ev) => {
                        if itx.send(AppEvent::Term(ev)).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "input read failed");
                        break;
                    }
                },
                Ok(false) => {
                    if itx.is_closed() {
                        break;
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %e, "input poll failed");
                    break;
                }
            }
        }
    })?;

    // player events
    let mut prx = player.subscribe();
    let ptx = tx.clone();
    tokio::spawn(async move {
        loop {
            match prx.recv().await {
                Ok(e) => {
                    if ptx.send(AppEvent::Player(e)).is_err() {
                        break;
                    }
                }
                Err(RecvError::Lagged(n)) => tracing::debug!(n, "player events lagged"),
                Err(RecvError::Closed) => break,
            }
        }
    });

    app.start();
    if let Some(check) = update_check {
        let utx = tx.clone();
        tokio::spawn(async move {
            if let Some(v) = check.await {
                let _ = utx.send(AppEvent::UpdateAvailable(v));
            }
        });
    }
    // Adaptive frame rate: full `ui.fps` only while something animates
    // (playing, boot, decrypt, glitch, eased selection, spinners); otherwise a
    // few frames per second. Events always redraw immediately.
    let fps = app.config.ui.fps.clamp(10, 60) as f64;
    let start = Instant::now();
    let mut next = tokio::time::Instant::now();
    let result: anyhow::Result<()> = loop {
        tokio::select! {
            _ = tokio::time::sleep_until(next) => {}
            Some(ev) = rx.recv() => {
                app.on_event(ev);
                while let Ok(ev) = rx.try_recv() {
                    app.on_event(ev);
                }
            }
        }
        if app.quit {
            break Ok(());
        }
        app.tick(start.elapsed().as_secs_f64());
        let period = if app.animating() { 1.0 / fps } else { 1.0 / IDLE_FPS };
        next = tokio::time::Instant::now() + Duration::from_secs_f64(period);
        if app.force_redraw {
            app.force_redraw = false;
            // Sixel is erased by overdraw – clear so images are re-sent
            if let Err(e) = term.clear() {
                break Err(e.into());
            }
        }
        let _ = queue!(term.backend_mut(), BeginSynchronizedUpdate);
        let drawn = term.draw(|f| {
            crate::ui::draw(&mut app, f.buffer_mut());
            if quantize {
                crate::term::quantize_buffer(f.buffer_mut());
            }
        });
        if let Err(e) = drawn {
            break Err(e.into());
        }
        let _ = queue!(term.backend_mut(), EndSynchronizedUpdate);
        let _ = term.backend_mut().flush();
    };

    match &result {
        Ok(()) => tracing::info!("main loop finished: user quit"),
        Err(e) => tracing::error!(error = %e, chain = ?e, "main loop failed"),
    }
    app.save_config();
    player.stop();
    platform.shutdown();
    drop(term);
    drop(guard);
    result
}
