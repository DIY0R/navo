//! Randomised UI stress test: long key / mouse sequences (view switches,
//! scrolling, density toggles, full screen, provider switches) interleaved
//! with resizes, drawn through a real `Terminal` (diff + escape codes) after
//! every event, with half-block and Sixel covers. Any panic fails the test.
//!
//! Added after an unexplained exit of `navo --demo` right after `3` following
//! list scrolling and density toggles.

use crate::app::AppEvent;
use crate::snapshot::{Scene, SnapshotOptions, snapshot_app};
use navo_core::config::Density;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;
use ratatui::{Terminal, TerminalOptions, Viewport};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

const KEYS: &[KeyCode] = &[
    KeyCode::Char('1'),
    KeyCode::Char('2'),
    KeyCode::Char('3'),
    KeyCode::Char('4'),
    KeyCode::Char('5'),
    KeyCode::Char('j'),
    KeyCode::Char('k'),
    KeyCode::Char('d'),
    KeyCode::Char('f'),
    KeyCode::Char('t'),
    KeyCode::Char('v'),
    KeyCode::Char('g'),
    KeyCode::Char('G'),
    KeyCode::Char('?'),
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Home,
    KeyCode::End,
    KeyCode::Tab,
    KeyCode::Esc,
    KeyCode::Enter,
    KeyCode::Backspace,
];

const SIZES: &[(u16, u16)] =
    &[(120, 36), (100, 30), (160, 45), (80, 24), (60, 18), (61, 20), (200, 60), (90, 26), (40, 12), (75, 33)];

fn event(rng: &mut Rng, w: u16, h: u16) -> Event {
    // mostly keys, some wheel scrolls and clicks anywhere on screen
    match rng.below(10) {
        0 | 1 => {
            let kind = if rng.below(2) == 0 { MouseEventKind::ScrollDown } else { MouseEventKind::ScrollUp };
            let (column, row) = (rng.below(w as usize) as u16, rng.below(h as usize) as u16);
            Event::Mouse(MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE })
        }
        2 => {
            let (column, row) = (rng.below(w as usize) as u16, rng.below(h as usize) as u16);
            Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column,
                row,
                modifiers: KeyModifiers::NONE,
            })
        }
        _ => Event::Key(KeyEvent::new(KEYS[rng.below(KEYS.len())], KeyModifiers::NONE)),
    }
}

fn run(seed: u64, sixel: bool, density: Density, steps: usize) {
    let mut rng = Rng(seed);
    let opts = SnapshotOptions { density, sixel, ..Default::default() };
    let mut app = snapshot_app(Scene::Home, opts);
    let (mut w, mut h) = (120u16, 36u16);
    // A fixed viewport: the terminal never asks the (absent) tty for its size,
    // so the test also runs without a terminal (CI, nohup).
    let options = TerminalOptions { viewport: Viewport::Fixed(Rect::new(0, 0, w, h)) };
    let mut term = match Terminal::with_options(CrosstermBackend::new(std::io::sink()), options) {
        Ok(t) => t,
        Err(e) => panic!("terminal: {e}"),
    };
    let mut t = app.t;
    for step in 0..steps {
        if rng.below(25) == 0 {
            (w, h) = SIZES[rng.below(SIZES.len())];
            let _ = term.resize(Rect::new(0, 0, w, h));
            app.on_event(AppEvent::Term(Event::Resize(w, h)));
        }
        let ev = event(&mut rng, w, h);
        let desc = format!("seed {seed} step {step} {w}x{h} sixel={sixel}: {ev:?}");
        app.on_event(AppEvent::Term(ev));
        if app.quit {
            app.quit = false;
        }
        t += 0.05;
        app.tick(t);
        if app.force_redraw {
            app.force_redraw = false;
            let _ = term.clear();
        }
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            term.draw(|f| crate::ui::draw(&mut app, f.buffer_mut())).map(|_| ())
        }));
        match r {
            Ok(Ok(())) => {}
            Ok(Err(e)) => panic!("{desc}: draw error {e}"),
            Err(_) => panic!("{desc}: draw panicked"),
        }
    }
}

#[tokio::test]
async fn random_ui_sequences_never_panic() {
    for seed in 1..=12u64 {
        let s = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let density = if seed % 2 == 0 { Density::Compact } else { Density::Comfortable };
        run(s, seed % 3 == 0, density, 400);
    }
}
