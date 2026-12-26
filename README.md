<p align="center">English · <a href="README.ru.md">Русский</a> · <a href="README.uz.md">Özbekça</a></p>

<p align="center">
  <img src="assets/logo.svg" width="88" height="88" alt="navo">
</p>

<h1 align="center">navo</h1>

<p align="center">Yandex Music and Spotify in the terminal, on Windows, macOS and Linux. A dark neon interface with covers and a live spectrum.</p>

<p align="center">
  <a href="https://github.com/DIY0R/navo/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/DIY0R/navo?style=flat-square&labelColor=0b0d12&color=2ef0ff"></a>
  <a href="https://github.com/DIY0R/navo/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/DIY0R/navo/total?style=flat-square&labelColor=0b0d12&color=5c6272"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/github/license/DIY0R/navo?style=flat-square&labelColor=0b0d12&color=5c6272"></a>
  <img alt="Windows, macOS and Linux" src="https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-5c6272?style=flat-square&labelColor=0b0d12">
</p>

<p align="center">
  <a href="https://diy0r.github.io/navo/">Website and guide</a> ·
  <a href="https://github.com/DIY0R/navo/releases/latest">Download</a>
</p>

<p align="center">
  <img src="docs/screenshots/demo.gif" alt="navo in action: start-up screen, track list with covers, synced lyrics, full-screen player" width="960">
</p>

<p align="center"><sub>Demo mode: tracks, artists and covers are fictional.</sub></p>

<table align="center">
  <tr>
    <td><img src="docs/screenshots/boot.svg" alt="Start-up screen: navo wordmark, version, audio device and accounts" width="300"></td>
    <td><img src="docs/screenshots/now-playing.svg" alt="Now playing: cover, synced lyrics and spectrum" width="300"></td>
    <td><img src="docs/screenshots/login.svg" alt="Yandex Music sign-in: QR code and a code for ya.ru/device" width="300"></td>
  </tr>
  <tr>
    <td align="center"><sub>Start-up</sub></td>
    <td align="center"><sub>Now playing</sub></td>
    <td align="center"><sub>Sign in with a QR code</sub></td>
  </tr>
</table>

## Features

- **Neon look** — a dark HUD in cyan and magenta: thin frames with corner brackets, `// section` labels, keycap hints, pixel-art icons and the Yandex and Spotify marks drawn with Unicode blocks. Names with emoji or flags no longer break the layout. Eight colour packs, three of them light (paper, day, pastel), switch with <kbd>o</kbd> right in the app; the calm look of 0.1 is one of them: `theme = "calm"`.
- **Motion** — a short start-up screen with your real audio device and accounts, the track title "decrypts" when it changes, a live mini equalizer on the playing row, a progress bar that pulses with the music, a spectrum with falling peaks. `animations = false` keeps everything still.
- **Yandex Music** — sign in with a code or a QR from your phone, My Wave, lossless FLAC, synced lyrics.
- **Spotify** — the official Spotify Soloist engine (sound comes out of navo) or remote control of the Spotify app.
- **Album covers** — Sixel in Windows Terminal in the player and the full-screen view, coloured blocks elsewhere, and a small cover in every row of a track list. Rows are two lines by default, one line with <kbd>d</kbd>. The accent colour is taken from the cover.
- **Spectrum visualizer** under the player and a full-screen "Now playing" view with synced lyrics.
- **Part of Windows** — media keys, the volume flyout with title and cover, toasts, Discord status.
- **One small binary**, written in Rust: about 0.5 % CPU when nothing is moving (0.1 used about 5 %). Tokens live in Windows Credential Manager.

The interface speaks Russian, English and Uzbek: pick one in the settings (`o`).

## Install

navo runs on Windows 10 and 11, on macOS 11 or newer (Apple Silicon and Intel) and on Linux. Every download is on the [latest release](https://github.com/DIY0R/navo/releases/latest) page, and `SHA256SUMS.txt` there lists the hash of each file.

### Windows

You need Windows 10 or 11 (x64) and [Windows Terminal](https://aka.ms/terminal) 1.22 or newer, which draws real covers.

**Installer.** Download `navo-setup-0.4.0-x64.exe` from the [latest release](https://github.com/DIY0R/navo/releases/latest). It installs navo for your user only, into `%LOCALAPPDATA%\Programs\navo` — no admin rights needed. It adds a Start-menu shortcut and offers three options: add `navo` to PATH, add a "navo" profile to Windows Terminal and a desktop shortcut (off by default).

**One line** in PowerShell:

```powershell
irm https://raw.githubusercontent.com/DIY0R/navo/main/install.ps1 | iex
```

It downloads the zip from the latest release, checks it against `SHA256SUMS.txt` and installs it into the same folder, with a Start-menu shortcut, `navo` on PATH and the Windows Terminal profile.

**Zip.** `navo-0.4.0-x86_64-pc-windows-msvc.zip` — unpack and run `navo.exe` from Windows Terminal. Verify downloads against `SHA256SUMS.txt` from the release: `Get-FileHash <file> -Algorithm SHA256`.

### macOS

macOS 11 or newer, Apple Silicon or Intel. **One line** in the terminal:

```sh
curl -fsSL https://raw.githubusercontent.com/DIY0R/navo/main/install.sh | sh
```

It finds the latest release, downloads the tarball for your Mac, checks it against `SHA256SUMS.txt`, puts `navo` into `~/.local/bin` and clears the quarantine flag. If that folder is not on PATH, the script prints the line to add. `NAVO_INSTALL_DIR=<folder>` installs somewhere else.

**Tarball.** Pick the archive for your Mac: `navo-0.4.0-aarch64-apple-darwin.tar.gz` for Apple Silicon (M1 and newer), `navo-0.4.0-x86_64-apple-darwin.tar.gz` for Intel. Check it with `shasum -a 256 <file>` against `SHA256SUMS.txt`, unpack it and move `navo` to `~/.local/bin`:

```sh
tar -xzf navo-0.4.0-aarch64-apple-darwin.tar.gz
mkdir -p ~/.local/bin && mv navo-0.4.0-aarch64-apple-darwin/navo ~/.local/bin/
xattr -d com.apple.quarantine ~/.local/bin/navo
```

The last line matters: a file downloaded in a browser is quarantined, and Gatekeeper refuses to start it because navo is only ad-hoc signed. The one-liner does this for you.

If `~/.local/bin` is not on PATH, add this line to `~/.zprofile` (zsh, the default shell) or `~/.bash_profile`, then open a new terminal window:

```sh
export PATH="$HOME/.local/bin:$PATH"
```

Terminals: iTerm2, WezTerm, kitty and Ghostty show covers as pictures. Terminal.app and Alacritty draw covers with blocks. Before macOS 26, Terminal.app has only 256 colours, and navo maps the theme to them.

`navo update` updates navo in place on macOS too.

### Linux

`navo-0.4.0-x86_64-unknown-linux-gnu.tar.gz` (x64, ALSA). The same one-liner works on Linux: it installs `navo` into `~/.local/bin` and checks the sum with `sha256sum`.

**From source** — Rust 1.85 or newer:

```powershell
git clone https://github.com/DIY0R/navo
cd navo
cargo build --release -p navo   # result: target\release\navo.exe
```

On Linux the build needs `pkg-config`, `libasound2-dev` and `libssl-dev`. On macOS it needs the Xcode command line tools (`xcode-select --install`); the result is `target/release/navo`.

Try the interface without any account: `navo --demo`.

## First launch

Start navo, pick a service with <kbd>P</kbd>, sign in with <kbd>L</kbd>.

### Yandex Music

1. Choose Yandex and press <kbd>L</kbd>. A large code and a QR code appear.
2. Scan the QR code with your phone or open [ya.ru/device](https://ya.ru/device) in any browser.
3. Sign in to your Yandex account and enter the code shown in navo.
4. Confirm — navo picks it up within a few seconds and loads your music.

The code is valid for 5 minutes; press <kbd>L</kbd> again for a new one. The login form also accepts an OAuth token instead. Full tracks and lossless need a Yandex Plus subscription; without it the service only gives previews. For FLAC set `quality = "lossless"`.

### Spotify

You need **Spotify Premium** and about ten minutes, once.

<details>
<summary>Why you need your own Spotify developer app</summary>

Since 2026 Spotify only lets third-party programs use the Web API in Development Mode: the app owner must have Premium and one Client ID serves at most five users. So navo can't ship one shared key for everyone — each user creates their own app. The unofficial librespot library no longer works for new accounts, and the official Spotify Soloist engine needs a personal key and may not be redistributed with navo.

</details>

1. **App.** Open [developer.spotify.com/dashboard](https://developer.spotify.com/dashboard) → Create app. Any name. Redirect URI exactly `http://127.0.0.1:43821/callback` (`127.0.0.1`, not `localhost`). API: Web API. Save and copy the **Client ID** from Settings; the Client Secret isn't needed.
2. **Soloist key.** In the same dashboard open [Spotify Soloist API Key](https://developer.spotify.com/dashboard/soloist) and generate a key.
3. **Soloist binary.** Download the Windows build from [Spotify's downloads page](https://developer.spotify.com/documentation/soloist/reference/downloads-and-updates), unpack it and put `soloist.exe` into `%LOCALAPPDATA%\navo\spotify\soloist\` (or point navo at your own path).
4. **Sign in.** In navo choose Spotify, press <kbd>L</kbd>, enter the Client ID and the key. A browser opens — click Agree.
5. **Pair, once.** Open Spotify on a phone or computer on the same network, tap the devices icon and choose "navo".

Without Soloist, navo can remote-control the Spotify app: `engine = "connect"` under `[spotify]`. Then only the Client ID is needed and the Spotify app plays the sound.

Spotify's limits for such apps: search returns up to 10 results per type, tracks are visible only in playlists you own, no My Wave, lyrics come from [LRCLIB](https://lrclib.net).

## Keys

| Key | Action |
|---|---|
| <kbd>Space</kbd> | Play / pause |
| <kbd>n</kbd> / <kbd>p</kbd> | Next / previous track |
| <kbd>←</kbd> <kbd>→</kbd> | Seek 5 s, 30 s with <kbd>Shift</kbd> |
| <kbd>[</kbd> <kbd>]</kbd> | Seek 30 s |
| <kbd>+</kbd> <kbd>-</kbd> | Volume |
| <kbd>j</kbd> <kbd>k</kbd> or <kbd>↓</kbd> <kbd>↑</kbd> | Move in the list |
| <kbd>g</kbd> / <kbd>G</kbd> | Top / bottom, also <kbd>Home</kbd> / <kbd>End</kbd> |
| <kbd>PgDn</kbd> / <kbd>PgUp</kbd> | A page down / up, also <kbd>ctrl+d</kbd> / <kbd>ctrl+u</kbd> |
| <kbd>Enter</kbd> | Play or open |
| <kbd>/</kbd> | Search |
| <kbd>Tab</kbd> | Sidebar or list |
| <kbd>Esc</kbd> | Back |
| <kbd>1</kbd> … <kbd>5</kbd> | My Wave, Liked, Playlists, Queue, Lyrics |
| <kbd>l</kbd> | Like |
| <kbd>s</kbd> / <kbd>r</kbd> | Shuffle / repeat |
| <kbd>f</kbd> | Full-screen now playing |
| <kbd>t</kbd> | Lyrics |
| <kbd>v</kbd> / <kbd>a</kbd> | Visualizer style / cover mode |
| <kbd>d</kbd> | List density: two-line rows with covers or one line |
| <kbd>o</kbd> | Settings: theme pack, cover accent, density, visualizer, covers, animations, transparency, icons, start-up screen. Saved at once |
| <kbd>P</kbd> | Switch service |
| <kbd>L</kbd> | Sign in or out |
| <kbd>?</kbd> | All keys |
| <kbd>q</kbd> or <kbd>Ctrl</kbd> <kbd>C</kbd> | Quit |

Mouse: click rows and tabs (a second click on the selected row plays it) and the player buttons; click the progress bar to seek and the volume bar to set the volume; the wheel scrolls lists. Any key or click skips the start-up screen. Media keys work even when the window isn't focused.

## Commands

| Command | What it does |
|---|---|
| `navo` | Open the player |
| `navo --demo` | Fictional music, without accounts or network |
| `navo doctor` | Check the terminal, audio device, network, accounts and Soloist |
| `navo update` | Update navo to the latest release (`--check` only checks) |
| `navo logout yandex` / `spotify` | Sign out of a service and delete its tokens |
| `navo terminal-profile install` / `remove` | Add or remove the "navo" profile in Windows Terminal (Windows only) |
| `navo --version` | Show the version |

| Variable | What it does |
|---|---|
| `NAVO_LOG=debug` | A detailed log in `%LOCALAPPDATA%\navo\navo.log` (`error`, `warn`, `info` by default, `debug`, `trace`) |
| `NAVO_HOME=<folder>` | Portable mode: everything in one folder, tokens in a file instead of Credential Manager |
| `NAVO_NO_WT=1` | Don't reopen in Windows Terminal |

If navo is started with a double click and opens in the old console window while Windows Terminal is installed, it reopens itself in Windows Terminal. From cmd, PowerShell or Windows Terminal it stays where it was started.

## Configuration

File: `%APPDATA%\navo\config.toml`. It may not exist — then defaults apply; write only what you want to change. Changes apply on the next start. A file from 0.1 loads as it is: the new options have defaults.

<details>
<summary>All settings with their defaults</summary>

```toml
language = "ru"            # "ru", "en" or "uz"; the first start takes the system language
# default_provider = "yandex"   # "yandex" or "spotify"; default: the last one used
quality = "high"           # "low", "high" or "lossless"
volume = 0.7               # 0.0 to 1.0
update_check = true        # look for a new release at start (every 12 h at most)

[ui]
art = "auto"               # "auto" (Sixel in Windows Terminal, blocks elsewhere), "sixel", "blocks", "off"
dynamic_theme = true       # accent colour from the cover
# accent = "#6E83FF"       # fixed accent colour
visualizer = "bars"        # "bars", "mirror", "wave" or "off"
show_lyrics = true
transparent = true         # keep the terminal background (dark packs only)
icons = "unicode"          # "unicode", "nerd" (needs a Nerd Font) or "ascii"
fps = 30
theme = "neon"             # colour pack: "neon", "calm", "phosphor", "amber", "synthwave" (dark),
                           # "paper", "day", "pastel" (light, always a solid light background); key o
density = "comfortable"    # "comfortable" (two-line rows with covers) or "compact"; key d
animations = true          # false: no decrypt, equalizer, glitch or pulse
boot = true                # start-up screen (dark HUD packs only; any key skips it)

[integrations]
media_keys = true          # media keys and the Windows volume flyout
discord = false            # Discord status
# discord_app_id = "…"     # your own Discord application id
notifications = true       # toast on track change

[spotify]
# client_id = "…"          # your app's Client ID
engine = "soloist"         # "soloist" or "connect"
# soloist_path = 'D:\Tools\soloist.exe'
device_name = "navo"       # name in Spotify's device list
redirect_port = 43821      # must match the Redirect URI
```

</details>

| What | Where |
|---|---|
| Settings | `%APPDATA%\navo\config.toml` |
| Log | `%LOCALAPPDATA%\navo\navo.log` |
| Spotify Soloist | `%LOCALAPPDATA%\navo\spotify\soloist\` |
| Cover cache | `%LOCALAPPDATA%\navo\cache\covers\` |
| Tokens and Soloist key | Windows Credential Manager, entries `navo` |

On macOS: settings in `~/Library/Application Support/navo/config.toml`; the log, Soloist and tokens (`secrets.json`, 0600) in the same folder; covers in `~/Library/Caches/navo/covers/`.

On Linux: settings in `~/.config/navo/config.toml`; the log, Soloist and tokens (`secrets.json`, 0600) in `~/.local/share/navo/`; covers in `~/.cache/navo/covers/`.

`NAVO_HOME` keeps everything in one folder (portable mode): settings in it, the log, Soloist and tokens (`secrets.json` instead of Credential Manager) in its `data` subfolder, the cache in `cache`.

## FAQ and troubleshooting

If something doesn't work, start with `navo doctor`: it checks the terminal, the audio device, the network, both accounts and Soloist, line by line.

<details>
<summary>No sound</summary>

navo plays to the default Windows output device — check it in Settings → System → Sound. Yandex plays only 30 seconds — no Yandex Plus subscription. Spotify is silent — check `soloist.exe`, the key and pairing; in remote-control mode the Spotify app plays the sound and must be running.

</details>

<details>
<summary>Coloured squares instead of covers</summary>

Real covers (Sixel) need Windows Terminal 1.22 or newer — update it. Other terminals get block covers by design.

</details>

<details>
<summary>Spotify asks to sign in again every six months</summary>

That's Spotify's rule: third-party sign-ins last 6 months and aren't extended. Press <kbd>L</kbd> and approve again.

</details>

<details>
<summary>Asked to update Soloist every three months</summary>

Spotify Soloist builds expire after 90 days. Download a new one from the [downloads page](https://developer.spotify.com/documentation/soloist/reference/downloads-and-updates) and replace `soloist.exe`. The key and pairing are kept.

</details>

<details>
<summary>"Unknown app" in the volume flyout</summary>

Windows identifies the app by its Start-menu shortcut, which the installer creates. The zip has no shortcut — install navo with the installer. Toasts need the shortcut too.

</details>

<details>
<summary>INVALID_CLIENT: Invalid redirect URI</summary>

The Spotify app's Redirect URI must be exactly `http://127.0.0.1:43821/callback`, with the same port as `redirect_port`.

</details>

More on the [website](https://diy0r.github.io/navo/faq.html). Still stuck — [open an issue](https://github.com/DIY0R/navo/issues) and attach `navo.log`, recorded with `NAVO_LOG=debug`.

## Privacy

navo talks only to Yandex Music and Spotify servers, plus LRCLIB for Spotify lyrics. The Discord status, if enabled, goes to the Discord app on your computer. No analytics, no servers of its own. Tokens are stored in Windows Credential Manager, or in a file with 0600 permissions on macOS and Linux; signing out (<kbd>L</kbd>) deletes them.

## Disclaimer

navo is an unofficial client. It is not affiliated with or endorsed by Yandex LLC or Spotify AB; Yandex Music, Yandex Plus and Spotify are trademarks of their owners. navo is meant for personal use with your own subscriptions (Yandex Plus, Spotify Premium) and is not meant for downloading music.

## License

[MIT](LICENSE). The Fixel font on the website is by MacPaw, SIL OFL 1.1.
