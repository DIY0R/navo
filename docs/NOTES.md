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
  (shields.io, dark label, cobalt for the release, neutral grey for the rest; labels are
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

- **Paths.** The brief says navo-core moved to a flat layout. On `main` (030ce16)
  `paths.rs` still uses `ProjectDirs`, which adds `\config` and `\data`; the flat
  version (`BaseDirs` + `navo`) was an uncommitted change in the lead's checkout on
  2026-12-10. The docs follow the brief and that change:
  `%APPDATA%\navo\config.toml`; `%LOCALAPPDATA%\navo\navo.log`;
  `%LOCALAPPDATA%\navo\spotify\soloist\soloist.exe`; `%LOCALAPPDATA%\navo\cache\covers\`;
  Linux `~/.config/navo/config.toml`, `~/.local/share/navo/` (log, Soloist,
  `secrets.json`), `~/.cache/navo/covers/`; `NAVO_HOME` → config in the folder,
  `data/` (log, Soloist, `secrets.json`), `cache/`. **If that change doesn't land, the
  docs are wrong** — grep for `LOCALAPPDATA` and `.config/navo` in the three READMEs
  and `config.html`, `spotify.html`, `install.html`, `faq.html` of every language.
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

## Update once the app is finished

- [ ] **Screenshots.** The README and the site expect `docs/screenshots/home.svg`
      (about 1152×760, 120×36 cells). Check `.frame figure` `aspect-ratio` in
      `site.css` against the real SVG.
- [ ] **Keys.** Check against the `?` overlay; update `keys.html` ×3 and the three
      READMEs.
- [ ] **`install.ps1`**, **Linux tarball name** and build deps, **login wording**
      (Yandex token field, Spotify setup fields, Soloist pairing prompt), **Discord
      app id**, **SmartScreen/signing** — same open questions as before, now in three
      languages each.
- [ ] **English UI.** When the TUI gets English strings, drop the "interface in
      Russian" lines (hero meta, install page, README features, `language` row).
- [ ] After the first release, check that the badges render.
