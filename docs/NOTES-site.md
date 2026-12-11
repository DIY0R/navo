# navo site — "neon" redesign notes

The site now matches navo 0.2 "neon": a dark terminal HUD, cyan and magenta on `#07070D`,
monospace display type, corner-bracket frames, `// section` labels, keycaps and zero-padded
indices. Plain HTML/CSS/JS, no build step, no CDN, no frameworks, no trackers.

## Decisions

- **Dark only.** The app has no light HUD, so the site has none either. The theme toggle,
  the `navo-theme` storage key, the early-theme inline script and the `.dark` tokens are gone
  from `_tools/stamp.py` and the CSS. `<meta name="color-scheme" content="dark">` and
  `theme-color #07070d` are stamped into every page.
- **Palette** comes from `crates/navo/src/wt.rs` and `theme.rs::Palette::neon()`:
  bg `#07070D`, fg `#E8F0FF`, cyan `#00E5FF`, magenta `#FF2BD6`, lime `#B6FF3B`,
  yellow `#FFD23F`, red `#FF3B6B`, blue `#4D7CFF`, selection `#123A4A`, line `#1B2236`.
  The quietest text (`--faint #7383B0`) is 4.6:1 on the background; muted text is 6.6:1.
  Colour marks data, state and controls only (links, current nav item, selected tab,
  `//` prefixes, `ok` in lime, the note caption in yellow). Frames are neutral hairlines.
- **Owner's bans honoured.** No accent strips on any edge, no gradient underline bars, no
  eyebrow pills: kickers are plain `// label` text (`.kick`, `.lbl`). The only thick
  borders are the 2 px bottom edge of keycaps (`kbd`, language switcher, step and sidebar
  indices), which is the keycap's neutral 3-D edge, not a coloured strip. Corner brackets
  on panels (`.hud`) are drawn as eight tiny background gradients; they are a frame.
- **Pixel art** from `crates/navo-tui/src/glyphs.rs` is redrawn as SVG: the 35×6 wordmark
  (inline in the hero boot screen), the Yandex and Spotify marks and four app icons as
  data-URI backgrounds on the feature cards (`.fact:nth-child(n)`). All crisp-edged.
- **Hero**: a HUD terminal window. The install one-liner types itself, `navo` is typed,
  the boot screen appears (pixel wordmark with a glitch, the four `> navo / audio / yandex /
  spotify` lines from `docs/screenshots/boot.svg`), then the real `home.svg` render fades in.
  The render's own title bar (top 34 px of 790) is cropped because the HUD bar replaces it.
  `[ replay ]` runs it again. Scanlines, vignette and grain are static overlays; a soft
  beam sweeps the window.
- **Chrome** (`stamp.py`): header as a HUD bar with the glitching wordmark, `v0.2.0`, a live
  four-bar equalizer, `[bracketed]` nav and three keycaps for the languages. Sidebar with
  `01…06` keycap indices and `├─ └─` tree sub-links. Pager as two HUD panels. Footer with
  `// guide` / `// project` columns and a one-line system status.
- **Content**: nothing was dropped. New copy in all three languages: the `// features` and
  `// install` kickers, the `[ replay ]` button, the copy button (`copy / copied`), the note
  caption (`// note` / `// заметка` / `// eslatma`, via `:lang()` in CSS).

## Typography

- **JetBrains Mono** 2.304 (Regular, Medium, Bold; `assets/fonts/JetBrainsMono-*.woff2`,
  ~94 KB each) for display, UI, keycaps and code. Licence: SIL OFL 1.1,
  `assets/fonts/OFL-JetBrainsMono.txt`. Covers Cyrillic and Uzbek Latin incl. ş ç ö ğ and
  ʼ (U+02BC) — checked in the UZ FAQ heading "Masʼuliyatdan voz keçiş".
- **Fixel Text** (already present, OFL, `OFL-Fixel.txt`) stays for long body copy on the
  guide pages: paragraphs, lists, table cells and answers read better proportional.
  Fixel Display was removed (three files, ~157 KB), so the font payload is roughly unchanged.

## Motion inventory (effects.css / site.js)

Everything animates transform or opacity only. Nothing animates layout.

| # | What | Where | How |
|---|---|---|---|
| 1 | Entrance rise | hero blocks, article | CSS, once |
| 2 | Cursor blink | hero prompt | CSS |
| 3 | Mini equalizer | header brand | CSS scaleY, four bars |
| 4 | Logo glitch | header/footer wordmark | CSS, two short bursts per 7 s |
| 5 | Pixel wordmark glitch | boot screen | CSS clip-path + translate |
| 6 | Scan beam | terminal window | CSS translateY, 7 s loop |
| 7 | Glow pulse | primary button | CSS opacity on a pseudo-element |
| 8 | Decrypt | h1, h2, `.sec-h` | JS scramble → resolve, once per heading when it scrolls into view |
| 9 | Screenshot reveal | terminal window | CSS opacity/scale transition after the boot |
| 10 | FAQ unfold | details | CSS, once per open |
| 11 | Data rain | canvas behind the hero | JS, ~22 % of columns active, 18 fps, DPR capped at 1.5; stops when the hero is off-screen or the tab is hidden |
| 12 | Typing / boot | terminal window | JS timers, cancellable, replay button |

## Reduced motion

`prefers-reduced-motion: reduce` sets every animation and transition to none. The rain
canvas, the beam and the boot layer are hidden; the screenshot is shown immediately; the
equalizer bars freeze at four different heights; the cursor is solid; the glitch slices are
hidden. `site.js` returns before the decrypt, rain and typing code, so nothing runs.

## Verifying

```
sh /tmp/navo-gen/assemble.sh   # or: cp -r docs/site/. _site && cp docs/screenshots/*.svg _site/screenshots/
python3 -m http.server 8765 --directory _site
chrome-headless-shell --no-sandbox --hide-scrollbars --window-size=1440,2600 \
  --virtual-time-budget=12000 --force-prefers-reduced-motion --screenshot=out.png http://127.0.0.1:8765/
```

Headless virtual time freezes rAF/compositor animations mid-way, so layout checks were done
with `--force-prefers-reduced-motion`; the live sequence was checked over the DevTools
protocol in real time (typing, boot, reveal), with a clean console on EN/RU/UZ pages and no
horizontal overflow at 390 px. Screenshots: `~/navo-agents/shots/site-cyber/`.
All 1041 internal links and asset paths on the 21 pages resolve.

## Known gaps

- The hero boot text is the app's real Russian boot screen on every language, by design.
- The grain overlay uses `mix-blend-mode: screen`; on very old browsers it simply doesn't show.
- `container-type: inline-size` sizes the boot text (`cqw`); browsers without container
  queries fall back to the author font size, which only affects the fake terminal text.
