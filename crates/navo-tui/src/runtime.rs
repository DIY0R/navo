//! Terminal setup/teardown and the event loop.

use crate::AppContext;
use crate::app::{App, AppEvent, ArtKind};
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
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;

static ACTIVE: AtomicBool = AtomicBool::new(false);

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

fn setup() -> anyhow::Result<(Terminal<CrosstermBackend<Stdout>>, Guard)> {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        prev(info);
    }));
    enable_raw_mode()?;
    ACTIVE.store(true, Ordering::SeqCst);
    let guard = Guard;
    execute!(stdout(), EnterAlternateScreen, EnableMouseCapture, EnableBracketedPaste, cursor::Hide)?;
    let mut term = Terminal::new(CrosstermBackend::new(stdout()))?;
    term.clear()?;
    Ok((term, guard))
}

/// Build the Sixel picker. Windows Terminal often can't answer capability
/// queries through ConPTY, so we trust `WT_SESSION` and force Sixel there.
fn make_picker(forced: bool) -> Option<ratatui_image::picker::Picker> {
    use ratatui_image::picker::{Picker, ProtocolType, cap_parser::QueryStdioOptions};
    let in_wt = std::env::var_os("WT_SESSION").is_some();
    let opts = QueryStdioOptions { timeout_ms: 300, ..Default::default() };
    let mut picker = match Picker::from_query_stdio_with_options(opts) {
        Ok(p) => p,
        Err(e) => {
            tracing::debug!(error = %e, "terminal query failed");
            Picker::halfblocks()
        }
    };
    tracing::info!(protocol = ?picker.protocol_type(), font = ?picker.font_size(), in_wt, "image picker");
    if picker.protocol_type() == ProtocolType::Sixel || in_wt || forced {
        picker.set_protocol_type(ProtocolType::Sixel);
        Some(picker)
    } else {
        None
    }
}

pub async fn run(ctx: AppContext) -> anyhow::Result<()> {
    let (tx, mut rx) = mpsc::unbounded_channel::<AppEvent>();
    let AppContext { providers, player, platform, config, http, audio_device } = ctx;
    player.set_volume(config.volume);
    let forced_sixel = config.ui.art == navo_core::config::ArtMode::Sixel;
    let mut app = App::new(providers, player.clone(), platform.clone(), config, Some(http), Some(tx.clone()));
    app.audio_device = audio_device;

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
        if let Err(e) = term.draw(|f| crate::ui::draw(&mut app, f.buffer_mut())) {
            break Err(e.into());
        }
        let _ = queue!(term.backend_mut(), EndSynchronizedUpdate);
        let _ = term.backend_mut().flush();
    };

    app.save_config();
    player.stop();
    platform.shutdown();
    drop(term);
    drop(guard);
    result
}
