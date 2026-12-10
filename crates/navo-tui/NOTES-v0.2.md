# navo-tui — v0.2 "neon" notes

What changed in the terminal UI for v0.2, how to verify it, what is still rough.
The v0.1 notes in `NOTES.md` still describe the architecture (app / runtime /
ui / art / theme / svg / snapshot); this file covers the redesign.

## What changed

### Look

- **Two palettes** (`theme.rs`): `Palette::neon()` (default) and
  `Palette::calm()` (the v0.1 colours). `Theme` now carries `pal`, `animations`
  and `fx()` (= neon + motion). The old constants (`theme::FG` …) remain as the
  calm preset so `art.rs` and tests keep compiling.
  Neon tokens: text `#E8F0FF`, muted `#8A96B8`, faint `#56628A` (lifted from the
  brief's `#4A5578`, which only reached 2.7:1 on the background; 3.3:1 now),
  line `#1B2236`, bg `#07070D`, cyan `#00E5FF`, magenta `#FF2BD6`, acid
  `#B6FF3B`, warn `#FFD23F`, error `#FF3B6B`. The cover accent is pushed through
  `theme::neonize` (OKLCH L ≥ 0.78, chroma ≥ 0.19, clipped to sRGB, ≥ 4.5:1).
- **HUD frame** (`ui/mod.rs`): one hairline under the header with the active
  provider tab underlined in cyan, the view title set into that line
  (`──┤ любимое · 27 треков ├──`), corner brackets `┌ ┐ └ ┘` with one-cell
  stubs, a `┬`/`┴` joint for the sidebar separator. No boxes.
- **Typography**: lowercase section labels (`// библиотека`, `// треки`),
  `[07]`-style zero-padded indices (`text::index`), keycaps `[space] пауза`
  in the status line and under the transport sprites, `03/27` queue position.
- **Icons**: transport controls are `glyphs::glyph(_, Size::Large)` sprites
  (2 rows), provider tabs use `brand(kind, Small)`, the login screen and the
  boot sequence use `brand(kind, Large)`. `icons.rs` (text icons) is only used
  when `ui.icons = "ascii" | "nerd"`. No emoji anywhere: `⏮ ⏭ ⏸` are gone.
- **Player bar** has room: 6 rows at ≥ 32 lines (cover 12×6, title, artist ·
  album, air, progress, two sprite rows + key hints) with a blank row above and
  below; 5 rows at 24–31 lines; the old 3-row bar below 24 lines.
- **Progress bar**: elapsed part is a cyan → magenta ramp, `●` head that
  pulses toward white with the low-end level (`app.level`), buffered part dim,
  two cells before the head glow.
- **Selection**: `▌` neon edge + a 12-step background ramp fading to the right
  (`widgets::selection`, `Theme::selection_ramp`). Calm keeps the flat tint.
- **Visualizer**: colour by height along the ramp, slowly falling peak caps
  (`app.peaks`, 0.9/s), mirror style gets caps on both sides, wave style is a
  vertical ramp.
- **Now playing** (`f`): big cover, the title in the 5×7 block font
  (`bigfont.rs` now has Cyrillic and a sextant 3-row variant for long titles,
  plain bold text as the last fallback), synced lyrics with the current line in
  cyan and a `▌` marker, neighbours dimmer, sprite controls with key hints,
  very dim "data rain" in the margins (neon + motion only).
- **Login**: large brand mark above `// вход в …`, the device code in cyan,
  keycap hints.

### Track lists (`ui/views.rs`)

- `ui.density = "comfortable"` (default): two lines per track, a 4×2
  half-block thumbnail where the index was, artist under the title, album
  column, `♥`/`E`/`недоступен` markers on the second line, the index
  right-aligned on the second line, the playing row shows a live 3-bar
  equaliser there (`■` when paused). `d` toggles density at runtime (saved).
- `ui.density = "compact"`: the one-line table with `[07]` indices.
- Search uses the same rows per group; group headers are `// треки` etc.
- Hearts are not shown inside «Любимое» (every row would have one).

### Text (`text.rs`)

- Everything drawn goes through `text::clean` → `text::truncate`: emoji,
  flags (regional-indicator pairs), ZWJ sequences, VS16, keycaps and skin tones
  are dropped; truncation is per grapheme cluster with `unicode-width`, so
  `Mexico Cartel🇲🇽` renders as `Mexico Cartel` and never as half a flag.
  Demo playlist «Зима ❄️🇫🇮» exercises this in the Home scene.
- `text::decrypt` is the scramble used on track change.

### Animations (all gated by `ui.animations`; glitch/rain/boot also by neon)

- **Boot** (`ui/boot.rs`, ≤ 900 ms, any key or click skips, `ui.boot = false`
  disables): wordmark reveal with a scanline sweep (0–35 %), RGB split +
  one-row tear (38–50 %), then log lines typed out with real data: version ·
  OS, audio device (`AppContext.audio_device`, filled by the binary from
  `Engine::output_device_name()`), one line per provider (account · plan, or
  «вход не выполнен» / «проверяем вход» if the auth check hasn't answered yet),
  cover mode. Large brand marks sit in the corner.
- **Track change**: the title scrambles and settles left → right over 350 ms
  (`app.decrypt_t0`, `text::decrypt`) in the player bar and in full screen.
- **Header glitch**: every 10–20 s a 120 ms RGB split of the `navo` wordmark
  with one torn character (`widgets::glitch_text`).
- **Skeletons**: a scanline sweep brightens the placeholder blocks.
- **Search caret** blinks.

### Performance (`runtime.rs`)

The frame loop is adaptive: `App::animating()` returns true while playing,
booting, decrypting, glitching, easing a selection, cross-fading the accent,
showing a spinner/skeleton or while peak caps are still falling; then the loop
runs at `ui.fps`. Otherwise it drops to 3 fps. Every event (key, mouse, player,
network) redraws immediately, so idle input latency is unchanged.

Sixel protocols are still encoded once per (url, w, h) on the blocking pool
and cached; they are never re-encoded per frame. List thumbnails are half
blocks (see below), so no Sixel data is sent for rows.

CPU of `navo --demo` in a tmux pty 120×36 (debug build, `ui.fps = 30`,
12-second windows, one core):

| build | idle (nothing playing) | playing | paused |
|---|---|---|---|
| v0.1 (`main`) | 5.1 % | 5.8 % | 5.4 % |
| v0.2 neon | 0.5 % | 5.6 % | 0.5 % |
| v0.2 calm | 0.5 % | 5.5 % | 0.6 % |
| v0.2 neon, compact rows | 0.6 % | 6.1 % | 0.6 % |

Idle and paused are the adaptive frame rate. Playing is still 30 fps, so it
measures the cost of one frame; the first v0.2 build was at 11 % here and
the fix is worth writing down:

- The tight-loop draw bench said 0.26 ms/frame, the real loop paid 1.6 ms.
  The difference is pacing: after a 33 ms sleep the core has clocked down
  and the caches are cold, so the same frame costs 5–10× more. `NAVO_PACED=1`
  on the bench reproduces this (`cargo test -p navo-tui --lib
  snapshot::bench::frame_time -- --exact --ignored --nocapture`); the
  `frame_time_terminal` bench adds the diff + escape-code cost.
- With that bench the hot spots were per-cell colour maths and per-cell
  loops in *our* (unoptimised) code: the progress ramp mixed in OKLab for
  every cell, the selection ramp set every cell, `fill` reset 4 320 cells,
  every `put` allocated. Now `Theme` precomputes a 64-step ramp
  (`Theme::ramp` interpolates in sRGB between steps), selection and the
  frame background go through ratatui's `set_style` (one call per colour
  run; dependencies are built with `opt-level = 1`), `text::truncate` returns
  a `Cow`, track lists and lyrics are `Arc`s so the view code no longer
  clones the list every frame, and the cover cache keeps a stamp instead of
  scanning a `VecDeque` on every thumbnail.
- Tight loop now: home 0.15 ms, now-playing 0.20 ms per frame (debug);
  paced: 1.1–1.4 ms.

Release builds were not measured (the server rule is no `--release`); the
ratio to v0.1 should hold, the absolute numbers will be several times lower.

### Config (`navo-core/src/config.rs`, serde defaults, old files load)

| key | values | default |
|---|---|---|
| `ui.theme` | `neon`, `calm` | `neon` |
| `ui.density` | `comfortable`, `compact` | `comfortable` |
| `ui.animations` | bool | `true` |
| `ui.boot` | bool | `true` |

`v0_1_config_loads_with_v0_2_defaults` in `config.rs` loads a v0.1 file.

### Screenshots and tests

- `svg.rs` draws sextants (U+1FB00–1FB3B), quadrants (U+2596–259F), `▔ ▕`,
  box-drawing joints `┌ ┐ └ ┘ ├ ┤ ┬ ┴ ┼`, `■` and `◀` as vector shapes.
- `navo screenshot --scene boot` is new; `--theme calm` and
  `--density compact` render the other variants. All nine scenes in
  `docs/screenshots/` are regenerated at 120×36 and were checked as PNG at
  120×36, 100×30 and 80×24.
- `tests/scenes.rs`: `every_scene_uses_only_text_font_symbols` renders every
  scene × {neon, neon+compact, calm} × {120×36, 100×30, 80×24, 60×18} and fails
  on any symbol outside the safe set (ASCII, Latin-1/Extended, Cyrillic,
  general punctuation, arrows, box drawing, block elements, sextants, braille,
  `▶ ◀ ■ ● ○ ♥ ♡ ♪ ⇄ ↻ ⌕ · … « » •`).
  `flags_and_emoji_in_names_are_dropped_cleanly` checks the demo playlist.
- `snapshot.rs::tests::hit_areas_match_the_layout`: row hit rects are
  contiguous and `rh` tall in both densities, transport hits are 2-row sprite
  rects with something drawn inside, tabs / help / progress / volume exist.

## Decisions

- **Sixel in lists: not done, on purpose.** Windows Terminal keeps Sixel
  pixels until the cells are overwritten; the only robust invalidation while
  scrolling is `term.clear()` on every offset change, which re-sends every
  image (player cover + up to 11 thumbnails) per key press and, outside DEC
  2026 terminals, flickers. A 4×2-cell Sixel thumbnail (≈ 40×40 px) gains
  little over 4×4 half-block pixels. So: thumbnails are half blocks everywhere
  (`ui::thumb`), the player-bar and full-screen covers stay Sixel. The
  existing `force_redraw` + protocol cache handle those as before.
- The binary (`crates/navo/src/main.rs`) got two small edits: it fills
  `AppContext.audio_device` and the screenshot command has `--theme` /
  `--density`. Nothing else outside `navo-tui` and `config.rs` was touched.
- Workspace version is still 0.1.0 (the boot line shows it); bumping is the
  lead's call.

## Known gaps and risks

- Sixel covers were again only verified by reasoning (no Windows box here).
  The large covers use the same code path as v0.1.
- The header glitch and the boot sequence run on the terminal's own text
  colours; on a light terminal background the neon palette is not designed to
  work (neither was calm).
- The "громкость" label under the volume ramp is only drawn in the 6-row bar.
- `bigfont` has no Latin accents (é, ü …): titles with them fall back to bold
  text in full screen.
- Search rows are laid out line by line; the scroll offset is kept in
  `ListState.offset` in lines, which differs from the other lists (rows).

## Glyph requests (`src/glyphs.rs`, not edited)

None blocking. Nice to have: `Glyph::Explicit` and `Glyph::Lossless` as
`Small` sprites are used nowhere yet (the lists show a plain `E`); a
`Glyph::Paused` small sprite would replace the `■` in the playing row.
