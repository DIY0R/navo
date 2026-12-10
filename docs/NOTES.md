# Docs — notes

Owner: agent "docs". Files: `README.md`, `README.en.md`, `docs/site/**`,
`.github/workflows/pages.yml`, this file.

## What is here

- `README.md` (Russian, primary) and `README.en.md`: logo, pitch, badges
  (shields.io, dark label, cobalt for the release and neutral grey for the rest),
  hero screenshot `docs/screenshots/home.svg`, features, install, first launch for
  Yandex and Spotify, keys, config (a commented example built from
  `navo-core/src/config.rs` defaults), FAQ in `<details>`, privacy, disclaimer, license.
- `docs/site/`: a static site in Russian (plain HTML and CSS, no build step), in the
  OpenFin style. Pages: `index` (landing), `install`, `yandex`, `spotify`, `keys`,
  `config`, `faq`.
  - `assets/tokens.css`, `effects.css`, `fonts.css`, `fonts/` are copied unchanged
    from the OpenFin design kit. Fixel is OFL (`fonts/OFL.txt`).
  - `assets/site.css` holds all site styles. `assets/site.js` has the theme toggle
    (a View Transitions reveal, saved in localStorage, follows the system theme by
    default), copy buttons on `.code` blocks, the segmented install picker,
    sidebar scrollspy, and a placeholder when the screenshot is missing.
  - Header, sidebar and footer are repeated in each HTML file. If you change the
    nav, change all seven files.
  - `assets/logo.svg` is a copy of `/assets/logo.svg`.
- `.github/workflows/pages.yml` deploys `docs/site` and copies `docs/screenshots/*.svg`
  into `_site/screenshots/`, so the README and the site use the same files. It runs
  on pushes to main that touch `docs/site/**`, `docs/screenshots/**` or the workflow,
  and on manual dispatch. Before the first run, set Settings → Pages → Source to
  "GitHub Actions".

## Local preview

```sh
rm -rf /tmp/site && cp -r docs/site /tmp/site && mkdir -p /tmp/site/screenshots \
  && cp docs/screenshots/*.svg /tmp/site/screenshots/ 2>/dev/null; \
  python3 -m http.server -d /tmp/site 8000
```

I checked it with headless Chromium at 1440 and 390 px, in light and dark. The
landing used a placeholder `home.svg` because the TUI screenshots weren't ready.

## Decisions

- **Config path.** The brief says `%APPDATA%\navo\config.toml`. `navo-core/src/paths.rs`
  uses `directories::ProjectDirs`, which on Windows adds `\config` and `\data`. So the
  real paths are `%APPDATA%\navo\config\config.toml`,
  `%LOCALAPPDATA%\navo\data\navo.log`, `%LOCALAPPDATA%\navo\cache\covers\` and the
  Soloist default `%LOCALAPPDATA%\navo\data\spotify\soloist\soloist.exe`. The docs
  use these real paths. If the lead flattens the paths in navo-core, update the
  README (both), `config.html`, `spotify.html`, `install.html` and `faq.html`
  (search for `\config\` and `\data\`).
- Header nav is "Обзор / Руководство / Релизы". The guide pages are listed in the
  sidebar, so they aren't listed twice.
- Spotify facts come from developer.spotify.com, read on 2026-12-10: the Soloist key
  is at Dashboard → "Spotify Soloist API Key" (`/dashboard/soloist`) and needs Premium;
  builds expire after 90 days; the binary must not be redistributed, so the docs link
  to the official downloads page instead of the zip; pairing means choosing the device
  in a Spotify app on the same network; Development Mode allows 5 users per Client ID
  and needs Premium; loopback redirects must be `127.0.0.1` with a port; refresh
  tokens last 6 months.
- Windows 10: the Spotify spectrum uses process-loopback capture (build 20348+), so
  the FAQ says it works only on Windows 11.
- The landing caption says the screenshot is demo data (honesty rule).

## Update once the app is finished

- [ ] **Screenshots.** The README and the site expect `docs/screenshots/home.svg`
      (about 1152×760, which is 120×36 cells). Other scenes (`now-playing`, `lyrics`,
      `login`) could go on `yandex.html` (the login scene with the QR) and `keys.html`
      (help overlay). Check the frame's `aspect-ratio` in `site.css` (`.frame figure`)
      against the real SVG size.
- [ ] **Keys.** Check against the `?` overlay. I synced the docs with the TUI
      worktree on 2026-12-10: Esc goes back; Tab toggles sidebar/list; 1–5 are
      Моя волна, Любимое, Плейлисты, Очередь, Текст; Home/End also work;
      Ctrl+Shift+L / H seek 30 s. Update `keys.html`, `README.md` and `README.en.md`.
- [ ] **`install.ps1`.** I don't know exactly what it does (installer or zip,
      checksum check, profile). The docs only say "downloads and installs the latest
      release". Update `install.html#oneliner` if it does more.
- [ ] **Linux tarball name** and Linux build dependencies (I assumed `libasound2-dev`,
      `libssl-dev`, `pkg-config`). Rust 1.85+ is assumed from edition 2024.
- [ ] **Login wording.** The Yandex token field ("Или вставьте OAuth-токен") and the
      Spotify setup fields follow the briefs. Check the real labels and the Soloist
      pairing prompt in navo.
- [ ] **English UI.** `language = "en"` exists in the config, but the TUI had no
      translations yet, so `README.en.md` says the UI is Russian. The config tables
      still list `en`.
- [ ] **Discord.** Is there a built-in `discord_app_id`? The docs say: enable
      `discord = true`, and set your own id if the status doesn't appear.
- [ ] **SmartScreen.** The FAQ says the installer is unsigned. Remove that if
      releases get signed.
- [ ] After the first release, check that the badges render (release and downloads
      show "no releases" until then).
