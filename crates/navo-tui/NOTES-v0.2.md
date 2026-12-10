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
  sparse "data rain" streams in the side margins (neon + motion + playing
  only, see below).
- **Login**: large brand mark above `// вход в …`, the device code in cyan,
  keycap hints.

### Track lists (`ui/views.rs`)

- `ui.density = "comfortable"` (default): two lines per track, a 4×2-cell
  thumbnail where the index was — the real cover as a Sixel image when the
  Sixel picker is active (≈ 40×40 px), a half-block mosaic otherwise and
  while the Sixel for that cover is still encoding — artist under the title, album
  column, `♥`/`E`/`недоступен` markers on the second line, the index
  right-aligned on the second line, the playing row shows a live 3-bar
  equaliser there (`■` when paused). `d` toggles density at runtime (saved).
- `ui.density = "compact"`: the one-line table with `[07]` indices.
- Search uses the same rows per group; group headers are `// треки` etc.
- Hearts are not shown inside «Любимое» (every row would have one).

### Sidebar (`ui/sidebar.rs`, pass 3)

The left column is a HUD panel now, not a text list.

- **Columns** (wide layout, 25 cells incl. the separator, from 92 terminal
  columns): `▌` edge at x+1, a two-cell icon column at x+3, labels at x+6,
  a status column right-aligned before the keycap, the keycap digit at
  x+21, the scrollbar at x+23. Icons are `glyphs::glyph(_, Size::Small)`
  (`≈ ♥ ♪ ≡ ¶`): faint when idle, `p.text` under the cursor, the accent on
  the active item. Keycaps `1`–`5` are drawn as small tiles (the digit on a
  slightly lifted background), so `27` queued tracks next to key `4` read
  as a count and a key, not as `274`.
- **Section headers** `// библиотека ─────` : `//` faint, label muted, a
  hairline (`line` mixed 30 % toward `faint`) running to the scrollbar
  column.
- **Active vs. focused.** The item whose view is open always carries an
  edge: full-neon edge + ramp + bold label while the panel has focus and
  the cursor sits on it; a dimmer edge (`dim(accent, 0.6)`), no ramp, bold
  label and accent icon when the track list has focus. With the panel
  focused the eased cursor (`app.side.visual`) gets the ramp wherever it
  is, and the active item keeps its dim edge, so both are always visible.
- **Playlist tree**: `├─` / `└─` guides in the icon column, names at the
  label column, counts right-aligned sharing the keycaps' right edge (rows
  without a keycap use that column too, so names keep 13 cells: «Ночная
  дорога 10»). The playlist that is playing (queue origin `Playlist(title)`
  of the active provider) shows the live `mini_eq` instead of its count,
  `■` when paused.
- **Live status**, real data only: «моя волна» a `●` in `ok` (acid) while
  the wave queue of this provider is playing, pulsing at 0.7 Hz in neon +
  motion, steady otherwise, dim when paused; «очередь» the queue length;
  «текст» `sync` when the current track's lyrics are synced.
- **System block** `// система`, three lines, when `rows + 7 ≤ height`:
  the provider's small brand mark + account (`name · plan`, the plan is
  dropped when it does not fit 17 cells), `◆` + stream quality in HUD
  spelling (`flac · 44,1 кГц`, `aac 256`; `◆` in `ok` for lossless), `◀)`
  + output device (the host-API prefix before ` · ` is stripped: `WASAPI ·
  Realtek(R) Audio` → `Realtek(R) Audio`). Hidden when the panel is short.
- **Scrolling**: headers, gaps and items are one row list; when it does not
  fit, `app.side.offset` scrolls it (one row of context around the cursor)
  and a `│` track with a `┃` thumb appears in the last column (thumb in
  `dim(accent, 0.6)` while focused, `faint` otherwise). `Hit::SideScroll`
  covers the track: a click jumps the cursor proportionally, the wheel
  scrolls the panel.
- **Narrow layout** (21 cells) from 80 to 91 columns: no status column,
  no counts, no system block, labels truncated with `…` at 10–12 cells.
  Below 80 columns the panel is hidden (it was hidden below 92 before; the
  list keeps ≥ 55 columns). Degrade order: system block → bottom air →
  counts/status → label width → scroll.
- **Motion** (`ui.animations`, neon): the cursor eases between rows as
  before; the wave dot pulses; when the panel gets focus a scanline sweeps
  down it once in 0.55 s (`App::side_focus_t0`, set in `tick` when the
  focus moves to `Pane::Sidebar`; `App::side_sweep()` returns the
  progress; the head mixes cell colours 50 % toward `primary` with a
  three-row tail). `animating()` includes the sweep; the pulse only runs
  while playing, which already keeps the frame rate up. Calm: same
  structure, flat tint, accent edge, no sweep, no pulse.
- `svg.rs` draws `┃` as a 2.5 px bar. The safe charset test gained `≈ ≡ ◆`
  (the small icons; text-presentation symbols that `glyphs` itself
  whitelists).
- Tests: `snapshot::tests::hit_areas_match_the_layout` checks one sidebar
  hit per item in order, one row tall, with text, left of the list;
  `sidebar_hits_at_small_sizes` checks 100×30, 80×24 (narrow), 120×20 and
  90×18 (scrollbar with a thumb, only visible items clickable) and that
  70×20 has no sidebar hits; `sidebar::tests::quality_spelling` covers the
  quality / device strings; `sidebar::tests::dump` (ignored) writes SVGs
  of the focused, sweeping, narrow, scrolling and calm panel to
  `/tmp/navo-shots`.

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

Sixel protocols are encoded once per (url, w, h) on the blocking pool and
kept in an LRU of 160 protocols (`CoverStore::sixel`, evicted one at a time
by last-drawn stamp — a clear-all would flip every visible image back to
half blocks for a frame). Thumbnails are requested only for visible rows and
never re-encoded per frame; a 4×2 thumbnail is a couple of KB of Sixel.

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

- **Sixel thumbnails in lists** (`ui::thumb`, `ui::sixel_image`). 4×2 cells,
  not 6×3: three-line rows would show seven tracks at 120×36 instead of
  eleven, and 4×2 ≈ 40×40 px is already a recognisable cover. Fallbacks: no
  picker, `ui.art = "blocks"`, compact density (no thumbnails at all), help
  overlay open, or Sixel not yet encoded → half-block mosaic.

  *How invalidation works.* Windows Terminal keeps Sixel pixels per cell and
  erases them when the cell is written; ratatui only writes cells whose
  content changed. ratatui-image marks the top-left cell of an image with the
  whole escape sequence as its symbol and `CellDiffOption::ForcedWidth(1)`,
  and every other covered cell `CellDiffOption::Skip`. `Cell::eq` compares
  `diff_option`, so:
  - image → text/background: `Skip`/`ForcedWidth` ≠ `None` → every cell is in
    the diff → the terminal gets a write (space or text) → pixels erased.
    This covers end of list, view switch, density toggle, `a` (covers off),
    rows scrolling off screen. No `term.clear()` needed.
  - same image, same place: the anchor cell is identical → nothing sent,
    image stays. The anchor's fg/bg/modifier are pinned to the plain
    background after rendering, otherwise the selection ramp under the row
    would make the anchor differ and re-send the thumbnail on every eased
    frame.
  - different image, same place (scroll): the anchor's symbol differs → the
    Sixel is re-sent; it starts with `ESC[4X` per row (ratatui-image's
    `clear_area`), so any text that was there is erased before the new
    opaque pixels land. Two rows with the same cover URL produce the same
    escape → not re-sent, which is correct (same picture).
  - something drawn *over* an image (help overlay): the overlay's cells are
    written → pixels under them erased; the rest of the thumbnails fall back
    to mosaics while `app.help` is set so no `Skip` cell survives under the
    overlay; closing it goes through `force_redraw` → `term.clear()` →
    everything re-sent. Same for fullscreen toggle, art mode toggle, resize.
  The dangerous case — a cell that is blank on screen and blank in the new
  buffer but still holds image pixels — cannot occur: a cell holds pixels
  only if the previous frame marked it `Skip`/`ForcedWidth`, and that always
  differs from a blank cell.

  *What the test covers* (`snapshot::tests::sixel_cells_are_written_when_they_stop_being_images`):
  `SnapshotOptions { sixel: true }` gives the demo app a Sixel picker
  (`Picker::halfblocks()` font 10×20, protocol forced to Sixel; in snapshot
  mode `request_sixel` encodes synchronously). The test renders the Home
  scene, then drives the real key handler through j, j×3, ↑, PageDown, G, g,
  PageDown×2, `?` open/close, `d` twice, `3` playlists (+j), `4` queue, `5`
  lyrics, `2` liked, `f` and Esc, `a`×2 (off) and `a` (Sixel). Each frame is
  a fresh buffer; for every consecutive pair it takes `prev.diff(&next)` and
  asserts: every cell that was an image cell and is not one any more is in
  the diff; an unchanged anchor is not in the diff; a changed anchor is; no
  `Skip` cell lies outside an image rectangle (rects reconstructed from the
  anchors); no image cells under the help overlay; at most the player cover
  survives in compact / lyrics / covers-off. Over the walk ~1 360 image cells
  are released, ~130 images re-sent, ~40 kept.

  *Not verified here*: Windows Terminal itself (no Windows box). What the
  lead should see: scrolling re-sends only the rows whose cover changed,
  rows with the same album cover do not flicker, nothing is left behind at
  the end of a list or after `d`, and the help overlay leaves no pixels.
  If WT turns out *not* to erase pixels on `ESC[4X`, the symptom would be
  old text under a new thumbnail after `d` compact → comfortable; the fix
  would be to also set `force_redraw` on `d`.
- **Data rain** (`ui/nowplaying.rs`): the full-screen layout reserves an
  8-cell side margin when `theme.fx()` (neon + animations) and the width is
  ≥ 100; the rain lives only in columns `1..=5` of each margin (so ≥ 2 cells
  from the cover, title, lyrics, spectrum and controls, which all sit inside
  `x0..right`), rows `1..height-3` (off the status line). One stream per odd
  column: speed 2.5–6.5 cells/s, tail 4–8 cells fading quadratically from a
  bright head (`line → primary` 0.85) to the hairline colour, then a 14–43
  row gap before the next drop, so two or three streams per side are visible
  at a time. Glyphs (`0–9 : |`) are hashed by column, row and drop number,
  so they stay put while a drop falls. Off when paused, when
  `ui.animations = false`, in calm, and below 100 columns (margins too thin).
  `nowplaying::tests::rain_is_vertical_streams_in_the_margins` checks
  placement, contiguity and head brightness at 120×36, 100×30 and 160×45;
  `nowplaying::tests::dump` (ignored) prints the three frames as text.
- The binary (`crates/navo/src/main.rs`) got two small edits: it fills
  `AppContext.audio_device` and the screenshot command has `--theme` /
  `--density`. Nothing else outside `navo-tui` and `config.rs` was touched.
- Workspace version is still 0.1.0 (the boot line shows it); bumping is the
  lead's call.

## Known gaps and risks

- Sixel thumbnails were verified with ratatui's own `Buffer::diff` (see the
  test), not in Windows Terminal; the large covers use the same code path as
  v0.1 and were confirmed by the lead to work there.
- After a scroll the rows whose cover is not encoded yet show the mosaic for
  one frame (the encode is ~1 ms on the blocking pool and its event redraws
  immediately). Covers that are already in the 160-entry protocol LRU appear
  at once.
- The rain needs 8-cell margins, so with effects on the full-screen content
  block is 8 cells narrower on each side than in calm (cover height is
  unchanged at 120×36).
- The header glitch and the boot sequence run on the terminal's own text
  colours; on a light terminal background the neon palette is not designed to
  work (neither was calm).
- The "громкость" label under the volume ramp is only drawn in the 6-row bar.
- `bigfont` has no Latin accents (é, ü …): titles with them fall back to bold
  text in full screen.
- Search rows are laid out line by line; the scroll offset is kept in
  `ListState.offset` in lines, which differs from the other lists (rows).

- The sidebar's status column is only 3–4 cells: queue counts above 9 999
  and playlist counts above 999 are truncated with `…` (the demo never gets
  there). The account line drops the plan when `name · plan` exceeds 17
  cells.
- The sweep is detected in `App::tick`, so a focus change made between two
  ticks (every key event is followed by a tick in the runtime) starts the
  sweep on the next frame; in snapshot tests set `side_focus_t0` by hand.

## Glyph requests (`src/glyphs.rs`, not edited)

None blocking. Nice to have: `Glyph::Explicit` and `Glyph::Lossless` as
`Small` sprites are used nowhere yet (the lists show a plain `E`); a
`Glyph::Paused` small sprite would replace the `■` in the playing row.
