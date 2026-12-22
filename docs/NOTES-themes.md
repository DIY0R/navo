# Theme packs and the settings screen — notes

Branch `feat/themes`, three commits on top of `8cf474b`:

| Commit | What |
|---|---|
| `feat(tui): colour theme packs, three dark and three light` | `UiTheme` variants, `Palette` packs, light-pack plumbing, contrast and render tests |
| `feat(tui): settings screen with live theme preview` | `View::Settings`, key `o`, sidebar entry, immediate save |
| `docs: theme packs and the settings key` | config / keys pages ×3, READMEs ×3, two new screenshots |

PNG renders of every pack (home scene, 120×36) and of the settings screen in every pack
are in `~/navo-agents/shots/themes/` (`home-<pack>.png`, `settings-<pack>.png`).

## Packs

Config id → `ui.theme`, Russian name is what the UI shows. All hex values are sRGB.

| id | Name | Kind | bg | text | muted | faint | accent / primary | secondary | ok | warn | error |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `neon` | Неон | dark, HUD | unchanged | unchanged | | | | | | | |
| `calm` | Спокойная | dark, quiet | unchanged | unchanged | | | | | | | |
| `phosphor` | Фосфор | dark, HUD, CRT | `#040906` | `#D6F5CF` | `#7FBF86` | `#4A8A58` | `#3DFF6F` | `#C8FF5A` | `#6CFFA6` | `#FFD54A` | `#FF6B6B` |
| `amber` | Янтарь | dark, HUD, CRT | `#0A0603` | `#FFE8C4` | `#D2A05A` | `#8F6A3A` | `#FFB000` | `#FF7A2A` | `#A6E36A` | `#FFD54A` | `#FF6464` |
| `synthwave` | Синтвейв | dark, HUD | `#0D0716` | `#F6ECFF` | `#B69BDA` | `#7C67A4` | `#FF5CAD` | `#FFA552` | `#62F0C8` | `#FFD166` | `#FF6B86` |
| `paper` | Бумага | light | `#F4EEE2` | `#2A241C` | `#6A5F50` | `#8A7E6E` | `#A6341B` | `#9A5A12` | `#24704A` | `#8F6400` | `#B3261E` |
| `day` | День | light | `#F7F9FC` | `#121A26` | `#4F5B6E` | `#74808F` | `#1E54E6` | `#7A3EE8` | `#1B7F4E` | `#8A5A00` | `#C62828` |
| `pastel` | Пастель | light | `#F5EEF8` | `#3A2F45` | `#6E5F7A` | `#8E8199` | `#B0467A` | `#46785A` | `#347254` | `#8C5E12` | `#C0392B` |

`neon` and `calm` are byte-identical to `main` in every scene (test
`neon_and_calm_are_unchanged` compares the palette structs; the committed SVGs under
`docs/screenshots/` only differ by the new sidebar row «◈ настройки o»).

A pack is a `Palette` with four new fields on top of the colour roles:

- `name` — Russian display name.
- `light` — paints a solid light background everywhere, `transparent` is ignored.
- `hud` — "HUD grammar": glitch, data rain, boot screen, corner brackets, selection
  edge. `Palette::is_neon()` now returns this flag, so every existing `is_neon()`
  branch applies to neon, phosphor, amber and synthwave.
- `ink` — the chrome colour that does **not** follow the cover accent: logo, frame
  corners, play button, the hot lyric line, the big sign-in code, help-overlay keys.
  Neon's ink is its primary, calm's is its text colour, so both stay unchanged.
- `hue_lock` — 0.8 on the two CRT packs: the cover accent's hue is pulled toward the
  pack's primary (`pull_hue`), so a pink cover gives a yellow-green accent on
  phosphor and an orange one on amber instead of breaking the monochrome look.

`Palette::adapt_accent(c)` is the single entry for cover accents: hue lock, then
`neonize` (dark HUD), `inkify` (light: darken until ≥4.5:1 against the light bg)
or `ensure_contrast` (dark quiet). `Theme::with_palette` forces
`transparent = false` for light packs.

## The key

`o` opens and closes «Настройки» (mnemonic: *options*; `s` is search in several
views, `t` and `p` are taken). It is in the sidebar under «плеер» with the `◈`
icon, and in the help overlay under «вид».

In the settings view: `↑`/`↓` move, `←`/`→` change the value, `Enter` moves to the
next row, `Esc` or `o` closes and returns to the previous view. Mouse: clicking a
row focuses it, a second click on the focused row changes its value, clicking a
pack swatch in the gallery applies that pack. `h`/`l` are not
bound in settings (they keep their global meaning).

Rows: тема (with swatch strip + a gallery of all packs, two columns ≥68 cols),
акцент из обложки, прозрачный фон (disabled with a note on light packs), анимации,
заставка при запуске (disabled with a note on non-HUD packs), плотность,
визуализатор, обложки (sixel note when the picker is absent), иконки.

Every change calls `save_prefs()`: the `Config` is cloned and `Config::save` runs on
`spawn_blocking`; the result arrives as `AppEvent::ConfigSaved` and a failure shows
«не удалось сохранить настройки: …» in the status line. `v`, `a`, `d` go through
the same setters, so they also save immediately (they used to be written only on
exit). In tests and snapshots there is no event channel, so nothing is written.

## What changed for light packs

- `Theme::with_palette` forces a solid background; `bg_assumed == bg_solid`.
- Cover accents are darkened (`inkify`) to ≥4.5:1; pack accents are chosen with
  L ≤ 0.6 (checked in `every_pack_is_readable`).
- QR code: dark modules in pack text on a quiet zone of pack bg (before: fixed
  white-on-black); the quiet zone is two cells wide as before.
- Brand marks (Yandex / Demo) get a paper-white cut-out on light packs
  (`brand_on(kind, size, light)`); the cache key includes `light`.
- Frame corners mix `line` toward `ink` on light packs so the HUD brackets read.
- SVG export (`SvgOptions::for_theme`) uses the pack bg/text and a darker title bar
  when the background is light, so `docs/screenshots/home-light.svg` has the same
  chrome as the dark ones.
- Sidebar: with the extra «настройки» row the 80×24 layout was one row short; it
  now drops the inter-group gap instead of scrolling.
- Replaced `◂ ▸` with `‹ ›` on the value column so the "text font only" test passes.

Tests added: `every_pack_is_readable` (text ≥7:1, muted ≥4.5, faint ≥3,
accent/primary/secondary/ok/warn/error ≥4.5, adapted cover accents for 24 hues × 4
lightness ≥4.5, light accents L ≤0.6), `crt_packs_lock_the_hue`,
`neon_and_calm_are_unchanged`, `light_packs_are_never_transparent`,
`every_scene_in_every_pack` (10 scenes × 8 packs × 3 size/sixel combos, no panic, no
`Color::Reset` background on light packs), `settings_screen_changes_and_mirrors_the_config`,
`theme_ids_roundtrip` in navo-core.

## Decisions

- `a` (covers) now also writes `ui.art`; before it only cycled the runtime mode.
- Switching to Sixel from the settings screen needs a restart if the picker was not
  built at start-up; the row says so in its note.
- Light packs ignore `transparent` silently in config; the settings row explains it.
- Boot screen stays HUD-only (neon, phosphor, amber, synthwave); light packs and calm
  skip it as calm did before.
- `UiTheme` gained `ALL`, `id()`, `is_light()`, `FromStr` in navo-core; nothing else
  in `Config` changed (the self-update agent owns the rest of config.rs and main.rs).
- `navo screenshot --theme <id>` accepts every pack id; `--scene settings` and
  `--scene boot` were added to the scene list.

## Checks

`cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace` and `cargo check -p navo-core -p navo-tui -p navo
--target x86_64-pc-windows-gnu` all pass at the last commit.

## Left undone

- No per-pack tuning of the visualizer bar gradient beyond the `primary→secondary`
  ramp; it looks fine in all eight, but a dedicated spectrum colour per pack could be
  nicer on the CRT packs.
- The Sixel cover blend uses the pack bg for its border; the half-block fallback is
  checked, real Sixel on a light pack was only checked in the snapshot path.
- No "system" / auto light-dark switch; Windows Terminal does not expose it.
- The pack gallery is hidden when the main pane is too short to fit it under the
  rows (roughly under 20 rows); the theme row still cycles every pack.
