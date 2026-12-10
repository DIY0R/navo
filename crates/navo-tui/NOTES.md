# navo-tui — notes

The whole terminal UI of navo, plus the offline demo and SVG screenshots.
The binary (`crates/navo`) is a thin clap wrapper around it.

## Public API

```rust
pub struct AppContext { providers, player, platform, config, http }
pub async fn run(ctx: AppContext) -> anyhow::Result<()>;
pub fn demo_context() -> AppContext;
pub enum Scene { Home, Search, Lyrics, NowPlaying, Login, Wave, Queue, Help }
pub fn render_snapshot(scene: Scene, width: u16, height: u16) -> Buffer;
pub fn buffer_to_svg(buf: &Buffer, opts: &SvgOptions) -> String;
```

Also public: `navo_tui::demo` (DemoProvider, DemoPlayer, `synth_spectrum`) and
`navo_tui::theme` (colours, OKLab maths, `extract_accent`) — handy for other
crates' tests.

## Layout of the crate

| File | What |
|---|---|
| `app.rs` | All state + behaviour: `AppEvent` channel, key/mouse handling, queue/playback flow, wave refill + feedback, `report_play`, login polling, platform updates, config save |
| `runtime.rs` | Terminal setup/restore (also from the panic hook), input thread, player-event forwarder, frame loop with DEC 2026 synchronized updates, Sixel picker |
| `ui/` | Pure drawing into a `Buffer` (`mod.rs` chrome, `views.rs`, `nowplaying.rs`, `login.rs`, `help.rs`, `widgets.rs`, `bigfont.rs`, `qr.rs`) |
| `art.rs` | Cover fetch → disk cache (`paths::covers_dir()`, FNV-hashed names) → decode on the blocking pool → LRU (48) → half-block pixels cache / Sixel protocol cache |
| `theme.rs` | Palette, OKLab/OKLCH, WCAG contrast, k-means accent extraction, `cubic-bezier(0.22,1,0.36,1)`, accent cross-fade |
| `svg.rs` | Screenshot exporter |
| `snapshot.rs` | Deterministic scenes for docs/tests |
| `demo/` | Fictional catalogue (10 albums × 4 tracks, 5 playlists, 5 synced lyrics), procedural covers, DemoProvider, DemoPlayer |

## Behaviour notes / decisions

- Render loop: draws only on frame ticks (`ui.fps`, clamped 10–60); events are
  applied immediately. Provider calls are `tokio::spawn`ed and come back as
  `AppEvent`s; drawing never awaits.
- Progress interpolates between player snapshots (extrapolates while Playing).
- Spectrum: fast attack / exponential release smoothing on top of `spectrum()`.
- Selection highlight eases between rows (cross-fade of two row tints,
  140 ms); lyrics scroll exponentially toward the current line; accent
  cross-fades over 400 ms.
- Covers: Sixel when `WT_SESSION` is set (or `ui.art = "sixel"`, or the
  terminal answers the query), otherwise half blocks with rounded corners.
  While the help overlay is open Sixel is not drawn; closing it, resizing,
  toggling full screen or the art mode clears the terminal so images are
  re-sent. `a` cycles Sixel → blocks → off.
- The picker uses `Picker::from_query_stdio_with_options` (300 ms timeout)
  and falls back to the default font size 10×20 when ConPTY doesn't answer.
  If the real cell size differs a lot, Sixel covers may be slightly off-size.
- Login: device code shows a 3×5 block-font code, a half-block QR (dark on a
  light quiet zone so phones read it) and a countdown; browser flow opens the
  URL via `rundll32 url.dll` / `open` / `xdg-open`; setup form masks secrets.
- Wave: when `queue.is_wave()` and fewer than 3 remain → `wave_next(last 5)`.
  Feedback: Started on open, Finished/Skipped on leave, Liked on `l`.
- `report_play` on track end, or on skip after ≥ 30 s of listening.
- Platform: `update()` on state change and every second while playing,
  `track_changed()` on open (and again once the cover file is cached),
  media keys polled every frame. Demo covers are written as PNG to the cover
  cache so toasts/SMTC get a file.
- Config saved on exit: `default_provider` (= last used), `volume`,
  `ui.visualizer`. See requests below.
- Terminals smaller than 60×18 get a compact centred player; < 92 columns
  hides the sidebar, < 76 hides the album column, < 84 hides the bar
  visualizer, < 24 rows uses a 3-row player without cover.

## How to test

```
cargo test -p navo-tui
cargo run -p navo -- --demo
cargo run -p navo -- screenshot --scene now-playing --out /tmp/np.svg
```

Screenshots for the README live in `docs/screenshots/` (120×36, every scene).
Regenerate them with
`for s in home search lyrics now-playing login wave queue help; do navo screenshot --scene $s --out docs/screenshots/$s.svg; done`.

Lint with `cargo clippy -p navo-tui -p navo --all-targets --no-deps -- -D warnings`
(`--no-deps` because navo-core currently trips `clippy::should_implement_trait`
on `Queue::next`).

Verified manually in a real pty (tmux, 120×36): library loads with skeletons,
Enter plays, `f`/`Esc`, live search, `P` to the logged-out service, device-code
login completes, `q` exits with status 0, terminal restored, config saved.

## Known gaps and risks

- Real Sixel output was only checked by reasoning about ratatui-image, not on
  a real Windows Terminal (no Windows box here). Font size detection through
  ConPTY is the main risk.
- Nerd Font icon code points are untested visually.
- Search scroll ignores group header rows (results are capped at 20 rows, so
  it only matters on tiny terminals).
- No "add to queue"/"play next" keys yet (Queue supports it).
- Demo mode also saves config on exit (it uses the user's config).

## Requests for navo-core

- `Queue::next` fails `clippy::should_implement_trait` under `-D warnings`
  (rename to `skip_next` or add an `#[allow]`).
- `Config.last_provider: Option<ProviderKind>` separate from
  `default_provider`; today the UI writes the last used provider into
  `default_provider`.
- A way to tell the UI it runs in demo mode (e.g. `AppContext` flag) so the
  demo doesn't persist settings.
