# Docs — notes

Owner: agent "docs". Files: `README.md`, `README.ru.md`, `README.uz.md`,
`docs/site/**`, `.github/workflows/pages.yml`, this file.

## What is here

- **README** in three languages, the same facts in each:
  - `README.md` — English, the one GitHub shows;
  - `README.ru.md` — Russian;
  - `README.uz.md` — Uzbek (Latin, the owner's spelling, see below).
  A language line at the very top of each (`English · Русский · Özbekça`, the current
  one as plain text). Each links to its own language of the site. Logo, pitch, badges
  (shields.io, dark label, cyan `#2ef0ff` for the release since v0.2, neutral grey for the rest; labels are
  translated in ru/uz), hero screenshot `docs/screenshots/home.svg`, features, install,
  first launch for Yandex and Spotify, keys, config (a commented example built from
  `navo-core/src/config.rs` defaults), file locations, FAQ in `<details>`, privacy,
  disclaimer, license.
- **Site** `docs/site/` — static HTML and CSS, no build step at deploy, OpenFin style.
  - English at the root (`index.html`, `install.html`, `yandex.html`, `spotify.html`,
    `keys.html`, `config.html`, `faq.html`), Russian in `ru/`, Uzbek in `uz/` — the
    same seven pages, the same section ids (so `#anchors` survive a language switch).
  - Shared files stay in one place: `assets/` (`tokens.css`, `effects.css`,
    `fonts.css`, `fonts/` from the OpenFin kit, Fixel is OFL; `site.css`; `site.js`;
    `logo.svg`) and `screenshots/`. Pages in `ru/` and `uz/` use `../assets/…` and
    `../screenshots/…`.
  - **`_tools/stamp.py`** owns everything that repeats on each page: `<head>` (title
    and description are kept from the page, plus `og:*`, `canonical`, `hreflang`
    alternates for en/ru/uz and `x-default` → en), the header with the language
    switcher, the guide sidebar (sub-links are built from the article's `<h2 id>`),
    the pager and the footer. UI strings for all three languages are in its `S` table.
    **Edit only the `<article>` (guide pages) or `<main>` (index) by hand, then run
    `python3 docs/site/_tools/stamp.py`.** It is idempotent and checks that all 21
    pages exist. Pages workflow deletes `_tools` from the artifact.
  - **Language switcher**: three short links `EN RU UZ` next to the GitHub and theme
    icons; the current one in foreground, the others in `--faint`. Each link points to
    the same page in the other language. Works without JS.
  - **Remembered choice / redirect**: clicking the switcher saves `navo-lang` in
    localStorage (try/catch) and keeps the `#hash`. Only the root `index.html` has a
    redirect (inline script in `<head>`): if `navo-lang` is unset, it is set from
    `navigator.languages` (first of en/ru/uz, else en) — this is the one browser-language
    redirect, on the first visit; after that the root follows the saved value. `ru/` and
    `uz/` pages never redirect, so there is no loop. If localStorage is blocked, nothing
    redirects. Tested with headless Chromium and `--accept-lang` ru, uz, en-US, "de,uz",
    fr, and a direct visit to a `ru/` page with an `uz` browser.
  - `site.js` also localises the copy-button label by `<html lang>`.
- `.github/workflows/pages.yml` copies `docs/site` and `docs/screenshots/*.svg`
  (into `_site/screenshots/`, shared by all three languages), removes `_tools`.

## Local preview

```sh
rm -rf /tmp/site && cp -r docs/site /tmp/site && rm -rf /tmp/site/_tools \
  && mkdir -p /tmp/site/screenshots && cp docs/screenshots/*.svg /tmp/site/screenshots/ 2>/dev/null; \
  python3 -m http.server -d /tmp/site 8000
```

Screenshots for review: Playwright's headless shell
(`~/.cache/ms-playwright/chromium_headless_shell-*/…/chrome-headless-shell`) with
`--screenshot --window-size=1440,1500` (or `390,2400`), dark via
`--force-dark-mode --blink-settings=preferredColorScheme=0`, and
`--virtual-time-budget=8000` so the `.rise` animation has finished. On 2026-12-10 I
checked EN/RU/UZ index and the Spotify guide at 1440 and 390 px, light and dark: nothing
overflows; Russian is the longest, the Uzbek install picker (`Örnatuvçi`, `Manba kod`)
still fits at 390 px. Fixel renders `ş ç ö ğ ʼ`. `home.svg` was still a placeholder.

## Language rules (for whoever edits next)

- English: plain, short, sentence case, no marketing words, no exclamation marks.
- Russian: «ёлочки», «—». Numbers: decimal comma (`44,1 кГц`), thin no-break space for
  thousands.
- Uzbek: Latin in the owner's spelling — `ş ç ö ğ` instead of `sh ch oʻ gʻ`
  (`körsatkiç`, `böyiça`, `şunday`, `çiqariş`, `qöllanma`, `örnatiş`), `ʼ` (U+02BC) for
  the glottal stop (`maʼlumot`, `Nomaʼlum`). Careful with `g` vs `ğ`: `-ligi`
  (`balandligi`) and `sönggi` have a plain `g`; `buyruği`, `yangiroği`, `çiziği` have
  `ğ` (from `q`). The language name is `Özbekça`. Product terms stay in English
  (Windows Terminal, Spotify, Client ID, Soloist, Credential Manager, Yandex Music,
  Yandex Plus). The navo UI is Russian, so Uzbek text quotes Russian UI labels where
  the user has to find them: «Моя волна», «Или вставьте OAuth-токен».
- No emoji. Same facts in all three languages.

## Decisions

- **Paths.** The flat layout (`BaseDirs` + `navo`) is now on `main` in
  `navo-core/src/paths.rs`, so the documented paths are right:
  `%APPDATA%\navo\config.toml`; `%LOCALAPPDATA%\navo\navo.log`;
  `%LOCALAPPDATA%\navo\spotify\soloist\soloist.exe`; `%LOCALAPPDATA%\navo\cache\covers\`;
  Linux `~/.config/navo/config.toml`, `~/.local/share/navo/`, `~/.cache/navo/covers/`;
  `NAVO_HOME` → config in the folder, `data/`, `cache/`.
- "The interface is in Russian for now" is stated in all three languages (README
  features, site hero meta line, install page, `language` option) — the TUI has no
  English strings yet.
- Header nav: Overview / Guide / Releases (`Обзор / Руководство / Релизы`,
  `Asosiy / Qöllanma / Relizlar`). "Asosiy" (home) is shorter and more natural than a
  literal "overview".
- Disclaimer uses the legal names "Yandex LLC" (en, uz) and «ООО «Яндекс»» (ru).
- The Russian pages moved with `git mv`; that rename is in the README commit (it was
  staged first). Their content changed only for the paths, the `../` asset paths,
  the "interface is Russian" line and the Linux/portable paths in `config.html`.
- Spotify facts (from developer.spotify.com, read on 2026-12-10) are unchanged from the
  first version: Soloist key at Dashboard → "Spotify Soloist API Key", builds expire
  after 90 days, binary not redistributable, 5 users per Client ID in Development Mode,
  `127.0.0.1` loopback redirect, refresh tokens last 6 months.

## v0.1.0 pass (2026-12-10)

- **Screenshots.** `home.svg` is the hero everywhere (README `width="960"`, site
  `1188×790`, `.frame figure` aspect-ratio matches). The placeholder (`.ph`, `.missing`,
  the JS fallback) is gone. Under the hero: a row of `now-playing`, `login`, `lyrics`
  (`.shots` in `site.css`; three columns, a swipeable strip at ≤640 px with the third
  card peeking). READMEs: a two-row `<table>` with 300 px images and `<sub>` captions.
  Looked at critically: they are good. Covers render as blocks in the SVGs (there is no
  Sixel in SVG), so captions don't promise "real covers". In `now-playing.svg` there is a
  dark band under the cover (rows below the art) — a TUI detail, reported here only.
- **Commands.** New section `install.html#commands` (×3) and `## Commands` in the
  READMEs, from `crates/navo/src/main.rs` and `wt.rs`: commands, `NAVO_LOG`,
  `NAVO_HOME`, `NAVO_NO_WT`, the double-click reopen in Windows Terminal. The hidden
  `play-test` and the `screenshot` dev command are not documented. The tables use
  `.tbl.stack.cmds` (one column per row on phones).
- **Troubleshooting** starts with `navo doctor`: new first section `faq.html#doctor`
  (×3), first line of the README FAQ, FAQ lead, and "attach `navo.log` recorded with
  `NAVO_LOG=debug`".
- **Keys** checked against `navo-tui/src/ui/help.rs` and `app.rs`: the overlay matches
  the table. Fixed: `a` cycles Sixel → blocks → off (there was a non-existent "auto"),
  `r` says "queue" like the app; added <kbd>Home</kbd>/<kbd>End</kbd>, <kbd>PgUp</kbd>/
  <kbd>PgDn</kbd> (in the app, not in the overlay) and the mouse details (second click
  plays, player buttons, volume bar click and wheel).
- **Install.** Asset names are now the exact 0.1.0 names (`navo-setup-0.1.0-x64.exe`,
  `navo-0.1.0-x86_64-pc-windows-msvc.zip`, `navo-0.1.0-x86_64-unknown-linux-gnu.tar.gz`,
  `SHA256SUMS.txt`) in the READMEs, `index.html` and `install.html` — **bump them on the
  next release** (`grep -rn 0.1.0 README* docs/site`). Installer wording follows
  `installer/navo.iss`: per-user into `%LOCALAPPDATA%\Programs\navo`, no admin, Start
  menu shortcut always, tasks "Add navo to PATH", "Add a navo profile to Windows
  Terminal", "Desktop shortcut" (unchecked). `install.ps1`: zip + SHA256 check, same
  folder, PATH, Start menu shortcut, WT profile, no Apps entry — so the uninstall text
  now has a separate path for it (`navo terminal-profile remove`, delete folder,
  shortcut, PATH entry).
- **Checked** with headless Chromium (`--no-sandbox --disable-gpu` is now needed or it
  crashes): EN/RU/UZ index at 1440 light and 390 dark, EN index 1440 dark, install page
  EN 1440 dark, RU 390 light, UZ 390 dark, UZ FAQ 1440 light. Nothing overflows; the
  commands tables stack on phones. A `#hash` in the URL gives a blank headless shot —
  screenshot the page without it and crop.

## v0.2.0 "neon" pass (2026-12-10)

Source of facts: `crates/navo-tui/NOTES-v0.2.md`, `src/ui/help.rs`, `src/app.rs` and
`navo-core/src/config.rs` on `feat/cyber` (read, not edited).

- **READMEs (×3).** Pitch line now mentions the dark neon interface. Features: new
  "Neon look" and "Motion" bullets first-ish (after the intro, before the services),
  "Album covers" now covers the list thumbnails and <kbd>d</kbd>, CPU figure in the exe
  bullet. Gallery: `boot`, `now-playing`, `login` (300 px each); `lyrics` dropped — four
  columns don't fit GitHub's README width and `now-playing` already shows lyrics. Keys:
  <kbd>d</kbd> row, "any key or click skips the start-up screen". Config: the four new
  `[ui]` options and "a file from 0.1 loads as it is". Asset names bumped to 0.2.0.
- **Release badge.** `#00e5ff` makes shields.io pick white text (brightness 0.64 < its
  0.69 threshold), which is unreadable; `#2ef0ff` is the closest cyan that gets dark
  `#333` text. Checked by fetching both badges.
- **Site identity.** `assets/tokens.css`: dark `--brand`/`--brand-ink`/`--ring` =
  `#00e5ff`, `--brand-2` = magenta `#ff2bd6`, used in one place only: text selection in
  dark mode (`site.css`). Light: `--brand` `#00788c` (5.2:1 on white), `--brand-ink`
  `#006f83` (5.8:1 on white, 5.2:1 on `--muted`). Frame glow in dark is cyan. Site
  `assets/logo.svg` stroke is now `#00E5FF`. The repo's root `assets/logo.svg` (README,
  app icon) is not mine and stays cobalt — **request for the lead:** recolour it too, or
  revert the site logo if the icon stays.
- **Site content (×3).** `index.html`: hero paragraph, section title "One neon
  interface", new facts "Neon look" and "Motion" (with the 0.5 % CPU line), covers fact
  rewritten, gallery `boot` / `now-playing` / `login` (kept three columns; four would be
  ~290 px wide, too small to read terminal text). `keys.html`: <kbd>d</kbd> in View, boot
  skip in the mouse list. `config.html`: example, four rows in the options table, `fps`
  row explains the 3 fps idle rate, "written on exit" now includes list density, old-file
  sentence. `install.html` and `index.html`: asset names 0.2.0.
- **Decision — covers in rows.** The brief said "real images in Windows Terminal" for
  list rows, but the TUI notes say row thumbnails are half blocks everywhere (Sixel only
  in the player bar and full screen, on purpose). The docs say "a small cover in every
  row" and the release notes state the block rendering under known limitations.
- **Decision — CPU numbers** are from the TUI notes (debug build, tmux): "about 0.5 %
  when nothing moves, about 5 % in 0.1". Playing still runs at `ui.fps`.
- `docs/releases/v0.2.0.md`: English, then short ru/uz paragraphs; the workspace
  version on `feat/cyber` is still 0.1.0 — the lead bumps it before tagging.
- **Checked** with headless Chromium, `index`, `keys`, `config` × EN/RU/UZ × 1440/390 ×
  light/dark (36 shots), using the v0.2 SVGs from the cyber worktree copied into the
  preview (main still has the v0.1 ones and no `boot.svg`). Nothing overflows; the
  config example scrolls inside its code block on phones as before; the `.shots` strip
  shows `boot` first. Cyan links are readable in both modes.

## Open

- [ ] `install.ps1` creates the Start menu shortcut **without** the AppUserModelID
      `DIY0R.navo` that the installer sets, so after the one-liner the volume flyout may
      still say "Unknown app". The FAQ only promises the label with the installer. Fix
      belongs to whoever owns `install.ps1`.
- [ ] **English UI.** When the TUI gets English strings, drop the "interface in
      Russian" lines (hero meta, install page, README features, `language` row).
- [ ] **Discord app id** and **SmartScreen/signing** wording — unchanged, verify after
      the first public release.
- [ ] After the first release, check that the badges render.
- [ ] After the cyber merge: `docs/screenshots/boot.svg` must exist on `main`, or the
      READMEs, the site gallery and the release notes show a broken image.
- [ ] Root `assets/logo.svg` is still cobalt while the site logo is cyan (see v0.2 pass).
