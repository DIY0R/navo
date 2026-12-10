# navo-tui — polish notes (v0.2.0)

Branch `feat/polish`. Two fixes, done in parallel with the sidebar rewrite, so
`ui/sidebar.rs`, `ui/mod.rs`, `ui/views.rs` and `snapshot.rs` were not touched.
Items for those files are listed at the end so the lead can apply them after
the merge.

## 1. Data rain keeps its distance (`ui/nowplaying.rs`)

- `nowplaying::draw` now has two steps: `draw_content` draws everything and
  returns the frame's **content zones** (`header`, `cover`, `title`, `artist`,
  `panel` = lyrics / up next including the `▌` marker two cells left of it,
  `spectrum`, `progress`, `controls` = sprites + key hints + tech + volume).
  Then the rain is drawn **last**, masked with those zones.
- A rain cell is written only if it is blank and its Chebyshev distance to
  every zone is `> RAIN_CLEARANCE` (= 2), so at least two clear cells always
  separate rain from content. The margin rule (rain only in columns
  `1 ..= margin - 3`) is still there; the mask is a second, layout-independent
  guarantee.
- Tests: `rain_keeps_its_distance_from_content` renders the full UI at
  120×36, 100×30 and 160×45 over 240 time steps each and asserts that no
  non-blank cell outside the zones (status line excluded) is within 2 cells of
  a zone, and that rain is actually visible. `distance_is_chebyshev` covers the
  helper. The existing streak test still passes.
- Observation: the glyphs reported from the real terminal (`─`, `·`, `/`,
  `+`) are not in the rain alphabet (`0-9 : |`). `/` and `+` are decrypt
  scramble characters, `─` and `·` occur in the library view's hairline and
  separators. They may have been terminal residue rather than rain — e.g. a
  Sixel cover that came out smaller than its cell rect (font size guessed
  wrong through ConPTY) leaves the `Skip` cells underneath showing whatever the
  terminal had there before. If it is seen again after this fix, that is the
  next thing to check (compare `picker.font_size()` in `navo.log` with the real
  font).

## 2. Crashes leave a trace

- `runtime.rs`: a new panic hook (installed once) replaces the chained one:
  1. restores the terminal (UI thread only, see below);
  2. builds a report: message, location, thread name and
     `Backtrace::force_capture()`;
  3. `tracing::error!` with the report;
  4. appends the report directly to `navo.log` (`navo_core::paths::log_file()`)
     with a `=== navo <version> crashed (unix time …) ===` header, in case the
     tracing writer is gone;
  5. prints one Russian line to stderr: `navo: аварийное завершение (file:line),
     подробности в …\navo.log`.
  Panics on non-UI threads (tokio workers, blocking pool, input thread) are
  logged the same way but do **not** restore the terminal or print to stderr:
  tokio catches those and the UI keeps running (a panicking Sixel encode simply
  yields no image), so tearing the terminal down would leave a running app on
  a cooked terminal. The UI thread is recognised by its name `main` (the event
  loop runs inside `#[tokio::main]`'s `block_on`).
- `runtime.rs`: when the main loop ends it logs `main loop finished: user quit`
  (info) or `main loop failed` with the error chain (error). `term.draw` /
  `term.clear` I/O errors end the loop with `Err` — before this change that
  exit left nothing in the log, which matches the report (window closed, empty
  log), so this is the most likely candidate for the unexplained exit.
- `crates/navo/src/main.rs`: logs `navo exiting normally` (info) or
  `navo exiting with an error` with the chain.

### Audit of view switch / list offset / density / Sixel thumbnails

Read: `app.rs` (`ListState`, `move_sel`, `open_side`, keys `1`–`5`, `d`, `f`,
`t`, mouse), `ui/views.rs` (`track_table`, `playlists`, `search`, `wave`,
`queue`), `ui/mod.rs` (`sync_list`, `cover`, `thumb`, `sixel_image`,
`body_area`), `art.rs` (cover / pixel / Sixel caches), ratatui-image 12's
Sixel `render` and ratatui-core's `set_stringn`.

- Offsets: every list goes through `ui::sync_list`, which clamps `sel` to the
  new length and `offset` to `len - height` before rendering; lists iterate
  with `skip(offset).take(height)` (no slicing). Search clamps its line offset
  too. Switching views or density cannot index past the end.
- Caches: no `unwrap` on cover / Sixel / pixel caches; `pixels.px` is read with
  `get`; ratatui-image's Sixel render uses `cell_mut` and skips images larger
  than the area. `widgets::put` guards the buffer bounds before `set_stringn`
  (which would panic out of bounds).
- No panic was found in the reachable layouts. To back that up,
  `src/stress.rs` drives the demo app through 12 × 400 random events (keys
  `1`–`5`, `j/k`, arrows, PgUp/PgDn, Home/End, `d`, `f`, `t`, `v`, `?`, Tab,
  Esc, Enter, wheel scroll and clicks anywhere) with random resizes between
  40×12 and 200×60, half-block and Sixel covers, comfortable and compact,
  drawing through a real `Terminal` (diff + escape output) after every event.
  It passes.

### Requests for the lead (files I must not edit)

Defensive fixes; none of them is reachable with today's layout constants, but
each is a debug-build panic (and a wrap-around in release) if a layout changes:

- `ui/views.rs:153`, `:316`, `:601` — `Rect::new(area.x - 1, …)` /
  `body.x - 1` → `area.x.saturating_sub(1)`.
- `ui/views.rs:170–171` — `area.x + c.idx - 2` and `idx_right - 3` →
  `(area.x + c.idx).saturating_sub(2)`, `idx_right.saturating_sub(3)`;
  `area.x + c.dur - 3` → `(area.x + c.dur).saturating_sub(3)`.
- `ui/views.rs:204` — `area.x + c.dur - 14` → `(area.x + c.dur).saturating_sub(14)`.
- `ui/views.rs:242`, `:247` — `(c.dur - 4, 4)` → `(c.dur.saturating_sub(4), 4)`.
- `ui/views.rs:486` — `cell(buf, body.x - 2, …)` → `body.x.saturating_sub(2)`.
- `ui/views.rs:496`, `:498` — `body.bottom() - 1` → `saturating_sub(1)`
  (body height can be 0 on short terminals).
- `ui/mod.rs:228` — `body.width - side_w` → `saturating_sub` (safe today only
  because `show_sidebar` requires width ≥ 92).
- Workspace `Cargo.toml`, `[profile.release] strip = true`: release backtraces
  from the new panic hook will have no function names. Suggest
  `strip = "debuginfo"` (keeps the symbol table, so frames are named) or
  `debug = "line-tables-only"` plus `split-debuginfo = "packed"` on Windows to
  get file:line as well.

No requests for `navo-core`.
