# macOS — notes (the app side)

Branch `feat/mac-app`, agent "mac-app". The release pipeline, `navo update`,
`install.sh` and the user docs belong to "mac-ship"; this file covers what the
program itself does on a Mac and why. Target: macOS 11+, Apple Silicon and
Intel. Nothing here was run on a real Mac by a person: compile checks for
`aarch64-apple-darwin` / `x86_64-apple-darwin` on Linux, tests on the GitHub
`macos-latest` runner (arm64, headless). The last section lists what that
leaves unverified.

## Summary of changes

| Crate | What |
|---|---|
| `navo-platform` | souvlaki on macOS (Now Playing + media keys), `osascript` notifications, `run_on_main_thread` (AppKit loop on the main thread), percent-encoded cover URLs |
| `navo-tui` | `term.rs`: terminal detection, 24-bit vs 256 colours, image-protocol hint; one quantisation pass after drawing; picker keeps kitty / iTerm2 / Sixel; new keys `[` `]` `ctrl+d` `ctrl+u`; labels say which protocol and terminal |
| `navo-audio` | CoreAudio listener: the stream follows the default output device (same rate/channels) |
| `navo-spotify` | Soloist: executable bit, quarantine removal, per-platform archive names, Intel-Mac message, Gatekeeper hint |
| `navo` | `main` hops to a second thread on macOS when media keys are on; `doctor` reports terminal, colours, images, integrations; `terminal-profile` prints a note |
| `navo-core` | doc comments only: macOS paths, the secrets.json decision, `ArtMode` / `media_keys` wording |

Windows and Linux behaviour is unchanged: every macOS path is behind
`cfg!(target_os = "macos")` or a terminal check that only fires there
(`TERM_PROGRAM=Apple_Terminal`, `NAVO_COLORS`). All existing tests and
snapshots pass unchanged, except one Soloist test that hard-coded
`soloist.exe` and now uses the platform binary name.

## 1. Media keys and Now Playing

**What macOS needs.** souvlaki's macOS backend is a thin layer over
`MPNowPlayingInfoCenter` (metadata, playback state, position) and
`MPRemoteCommandCenter` (play/pause/toggle/next/previous/seek-to handlers as
blocks). The handlers are delivered by MediaRemote through the *main dispatch
queue*, and MediaRemote only talks to processes that look like applications.
souvlaki issue #23 (the author of spotify_player reporting that the
`print_events` CLI example gets no events and shows no metadata) was closed
with "needs an event loop"; spotify_player's fix, still in its `main.rs`,
is to create a winit `EventLoop` — i.e. an `NSApplication` — and run it on the
main thread with no window, while the TUI runs on another thread.

**navo's design.** `navo_platform::run_on_main_thread(want, f)`:

- on Windows and Linux, and on macOS when `integrations.media_keys = false`
  or an SSH session is detected (`SSH_TTY` / `SSH_CONNECTION`, where AppKit
  cannot reach the window server and would abort), it just calls `f()`;
- on macOS with media keys on, it spawns the thread `navo-app` running `f`
  (the tokio runtime + TUI + audio engine, which do not care which thread they
  are on), then on the main thread calls `NSApplication::sharedApplication`,
  sets the **accessory** activation policy (no Dock icon, no menu bar, not in
  Cmd-Tab), `finishLaunching`, and pumps `CFRunLoopRunInMode(default, 0.25 s)`
  until the app thread is done. The slice loop instead of `[NSApp run]` makes
  shutdown race-free: nothing has to post an event to wake the loop. A panic
  on the app thread is re-raised on the main thread after the hook reported it.

`navo/src/main.rs` reads the config before the hop (only for the TUI without
`--demo`) so the decision is known before the tokio runtime exists.
`navo-tui` records the UI thread id (`UI_THREAD`) for the panic hook instead of
checking the thread name "main".

The souvlaki calls themselves (`set_metadata`, `set_playback`, `attach`) run on
the existing `navo-smtc` worker thread, the same one that drives SMTC on
Windows; on macOS that thread has no window to pump and simply waits on its
channel. Media-key events land in `KeyQueue` and reach the TUI through
`poll_keys()` exactly as on Windows (play, pause, toggle, next, previous,
seek-to from the Control Center scrubber; AirPods stem gestures are
`togglePlayPause` / `nextTrack` / `previousTrack` system-wide, so they arrive
the same way).

Cover art: souvlaki loads the cover with `NSImage initWithContentsOfURL:` from
the string we pass to `NSURL URLWithString:`, so the path is now
percent-encoded on macOS (`file:///Users/x/Library/Caches/navo/covers/…`).
Windows keeps the raw `file://C:\…` form its backend expects.

Dependencies added for the macOS target only: `souvlaki 0.9.3` (pulls the old
`objc 0.2`, `block`, `core-graphics`, `dispatch`), `objc2 0.6`,
`objc2-app-kit 0.3` (features `NSApplication`, `NSResponder`,
`NSRunningApplication`), `objc2-core-foundation 0.3` (`CFRunLoop`, `CFDate`,
`CFString`). souvlaki 1.0 (a rewrite on `objc2`) is announced but not published.

Fallback noted from spotify_player, **not** applied: it sets
`set_playback(Playing)` right after `attach` because "otherwise the metadata
does not show up". navo sends the real state on the first `update`; if testers
see an empty Now Playing card, try that one-liner in `smtc::spawn` after
`attach` on macOS.

## 2. Notifications on track change

`osascript -e 'on run argv … display notification (item 1 of argv) with title
(item 2 of argv) subtitle (item 3 of argv) … end run' -- body title subtitle`,
run from the platform worker with the same 1.5 s trailing debounce as the
Windows toast and a 5 s kill timeout. Body = album (or artist when there is no
album), title = track, subtitle = artist. Arguments go through `argv`, so no
AppleScript quoting.

Why not the alternatives: an ad-hoc signed, unbundled binary has no bundle
identifier, so it cannot post `UNUserNotification`s itself;
`mac-notification-sys` borrows another app's bundle id to get around that and
uses the deprecated `NSUserNotificationCenter`; `terminal-notifier` is not
installed by default. `osascript` ships with macOS and has no such problem.

Caveats for the docs: the notification is attributed to **Script Editor**
(icon and name). On macOS 15+ it shows nothing until Script Editor is allowed
in System Settings → Notifications; the first `display notification` normally
triggers the permission prompt. No cover image (`display notification` has no
icon parameter). `navo doctor` prints this hint.

## 3. Covers

`ratatui-image`'s `Picker::from_query_stdio_with_options` already detects kitty
graphics (kitty, Ghostty), iTerm2 inline images (iTerm2, WezTerm) and Sixel.
`runtime::make_picker` used to discard anything that was not Sixel; now it
keeps the detected protocol and only forces Sixel inside Windows Terminal
(`WT_SESSION`, where the query is swallowed by ConPTY) or when the user set
`ui.art = "sixel"` and the query found nothing. `art::encode_sixel` encodes
with the picker's protocol (the name is historical; `ArtKind::Sixel` means
"terminal images").

`ui.art = "auto"` (`app::auto_images`): Windows Terminal → images; macOS →
query the terminal unless `term.rs` says it has none (Terminal.app, Alacritty,
VS Code) → blocks without a query; Linux → blocks, as before.

List thumbnails use the same protocol as the big cover: with Sixel and iTerm2
the image is text-like (erased by overdraw), and ratatui-image renders kitty
images as *Unicode placeholders* (U+10EEEE cells whose foreground colour is the
image id), which are also plain cells for `Buffer::diff`. Two kitty specifics:
`ui::sixel_image` no longer pins the anchor cell's style for kitty (it would
erase the id), and `term::quantize_buffer` skips placeholder cells. Kitty keeps
transmitted images in its own store (quota-managed); evicting our `Protocol`
cache does not delete them, which is fine at thumbnail sizes.

Per terminal, expected:

| Terminal | Big cover | Thumbnails | Colours | Notes |
|---|---|---|---|---|
| iTerm2 | iTerm2 inline | iTerm2 inline | 24-bit | `TERM_PROGRAM=iTerm.app` |
| WezTerm | iTerm2 inline | iTerm2 inline | 24-bit | also Sixel-capable; iTerm2 preferred by ratatui-image |
| kitty | kitty graphics | kitty graphics | 24-bit | |
| Ghostty | kitty graphics | kitty graphics | 24-bit | `TERM=xterm-ghostty` |
| Terminal.app ≤ macOS 15 | half blocks | half blocks | **256** (quantised) | no image protocol at all |
| Terminal.app macOS 26 | half blocks | half blocks | 24-bit | Tahoe added truecolor; still no images |
| Alacritty | half blocks | half blocks | 24-bit | no image protocol |
| tmux (inside any of the above) | query via passthrough | same | as outer | ratatui-image enables `allow-passthrough` |

Labels: the boot screen says e.g. `kitty · Ghostty` / `iterm2 · iTerm2`; the
settings row note on macOS reads "графика после перезапуска в iTerm2, kitty,
Ghostty или WezTerm".

## 4. Colours

`navo_tui::term::TermCaps::from_env` (pure, tested) decides `truecolor`:
`NAVO_COLORS=256|truecolor` overrides; `COLORTERM=truecolor|24bit` wins;
`TERM_PROGRAM=Apple_Terminal` is truecolor only on macOS ≥ 26 (checked with
`sw_vers -productVersion`, run only in that case); everything else is assumed
24-bit, as today.

macOS 26 (Tahoe) Terminal.app: Apple's release notes and the Tahoe Wikipedia
article say Terminal gained 24-bit colour and Powerline fonts; a hands-on
report on Hacker News agrees. Whether Tahoe's Terminal also sets
`COLORTERM=truecolor` is unknown, hence the version check.

When truecolor is off, `runtime::run` calls `term::quantize_buffer` once per
frame after `ui::draw`: every `Color::Rgb` fg/bg/underline becomes
`Color::Indexed(theme::xterm256(rgb))`, the nearest of the 6×6×6 cube and the
24-step grey ramp. One place, no pack has to know; light packs keep a solid
(quantised) background because the background cells are still painted. The
test `xterm256_picks_cube_and_greys` checks the mapping and that every pack's
background and text land on different indices. `navo doctor` uses the same
mapping for its own colours.

## 5. Keys

Audit of `app.rs` and `help.rs`: no binding uses Alt/Option or Cmd. Cmd never
reaches the terminal; Option+letter types a special character unless "Use
Option as Meta" is on, and even then it only adds an `ALT` modifier navo
ignores for letters, so nothing breaks either way.

Changes:

- `[` / `]` seek −30 / +30 s. Before, −30 was `H` or Shift+←, +30 only
  Shift+→ (or the dead `Ctrl+Shift+L`); Shift+arrows are fine in iTerm2 and
  Terminal.app but not every terminal delivers them, and `+30` had no plain key.
- `ctrl+d` / `ctrl+u` page down / up. Mac laptops have no PgUp/PgDn (Fn+↑/↓
  works in iTerm2; in Terminal.app it scrolls the window instead).
- Help overlay: "[ ] shift ←→ — перемотка на 30 с", "ctrl d u — страница вниз
  и вверх". Everything else (`space`, `n p`, `j k`, `g G`, `1–5`, `/`, `?`,
  `+ -`, `s r l f t v a d o P L q`, `Tab`, `Esc`, `Ctrl+C`) is modifier-free or
  Shift-only and works on a Mac keyboard.

Terminal.app specifics for the docs: Home/End scroll the window (use `g`/`G`),
PgUp/PgDn too (use `ctrl+d`/`ctrl+u`); Shift+← / Shift+→ do reach the app.

## 6. Audio

cpal uses CoreAudio. Device names come from `Device::description()` (e.g.
"MacBook Pro Speakers", "AirPods Pro"). The engine opens the default device's
default config and resamples everything to it with rubato, so 44.1 and 48 kHz
devices both work; Apple Silicon built-ins, AirPods and most displays are
48 kHz stereo.

Device changes: CoreAudio binds a stream to one `AudioDeviceID`; when AirPods
connect the system default moves but the old stream keeps playing through the
speakers. `output.rs` (macOS module) registers
`AudioObjectAddPropertyListener(kAudioObjectSystemObject,
kAudioHardwarePropertyDefaultOutputDevice)` (raw FFI, no new crate), and the
stream error callback sets the same flag for a device that disappears. The
cpal thread then waits 300 ms, opens the new default and, if it has the same
sample rate and channel count as the first device, swaps the stream. The
`Renderer` is shared between the successive streams behind a `Mutex` that is
only ever contended during the swap (`try_lock`, silence otherwise). A device
with another rate is not followed: the decoder's resampler and the position
clock are built for the first device's rate (`OutputShared.rate` is immutable),
so navo logs a warning and keeps the current stream. Windows and Linux keep
the original single-stream code path.

Visualizer for Spotify (Soloist / Connect): Windows uses WASAPI process
loopback; macOS has no equivalent without a virtual device or the
ScreenCaptureKit audio tap (needs permission). As on Linux, the visualizer gets
zeros for external playback. Yandex playback goes through our renderer and
the visualizer works.

## 7. Spotify Soloist

Spotify ships `soloist_release_osx_arm64.tar.gz` (Apple Silicon, macOS 13+),
plus Linux x86_64/arm64/arm32 and Windows x86_64. **No Intel Mac build**, no
Windows-on-ARM build. Builds expire after 90 days (exit code 10). The docs'
macOS steps are only `tar -xzf` and `./soloist --version`; nothing about
Gatekeeper, but a binary downloaded by a browser carries
`com.apple.quarantine` and an unsigned one gets killed on launch.

Changes in `soloist/process.rs`:

- `download_asset()` → the archive name for this OS/CPU; `platform_note()` →
  the Russian reason when there is none (Intel Mac, Windows ARM). Used by the
  Spotify setup field, `SoloistManager::start`, and `navo doctor`, so an
  Intel-Mac user is told to use `engine = "connect"` instead of being sent to
  download something that does not exist.
- `prepare_executable()` before every spawn (unix): `chmod +x` when the bit is
  missing, and on macOS `xattr -d com.apple.quarantine` (errors ignored).
- `spawn_error`: `EBADARCH` (86, "Bad CPU type in executable") joins
  `ENOEXEC` / 193 and names the right archive.
- `exit_error(None)` on macOS (killed by a signal) explains Gatekeeper and the
  `xattr` command — the fallback if the automatic removal failed.
- The binary is `soloist` (already handled by `exe_name()`); default location
  `~/Library/Application Support/navo/spotify/soloist/soloist`.

Not done: the `--pair`-only flow and the WebSocket protocol are
platform-neutral and untouched.

## 8. Secrets and paths

Tokens stay in `secrets.json` (0600) on macOS, as on Linux. The Keychain ties
an item's ACL to the code signature of the writer; navo is ad-hoc signed, so
every `navo update` would produce a new signature and a "navo wants to use
your confidential information" prompt (or an outright denial) for each item.
A file in the user's own Application Support folder is the honest option
until the binary is signed with a Developer ID. Documented in
`navo-core/src/secrets.rs`.

Paths (`directories::BaseDirs`, documented in `paths.rs`):

| What | macOS |
|---|---|
| config | `~/Library/Application Support/navo/config.toml` |
| log, `secrets.json` | `~/Library/Application Support/navo/` |
| Soloist | `~/Library/Application Support/navo/spotify/soloist/soloist` |
| covers | `~/Library/Caches/navo/covers/` |
| `NAVO_HOME` | everything under that folder (`config.toml`, `data/`, `cache/`) |

## 9. Other Windows-only bits

- `navo terminal-profile install|remove` on macOS prints: the profile is only
  for Windows Terminal; use iTerm2, Ghostty, kitty or WezTerm for covers,
  Terminal.app works without pictures. Linux output is unchanged.
- `navo doctor` on macOS: "Терминал" names the terminal, the expected image
  protocol (or why there is none), 24-bit vs 256 colours, a key hint for
  Terminal.app; a new "Интеграции" section reports media keys / Control Center
  (and the SSH limitation) and the osascript notifications with the Script
  Editor permission hint. Soloist "not found" shows the Intel-Mac note.
- Searched for `WT_SESSION`, `cfg(windows)`, `\r\n`, process handling: the
  Windows Terminal relaunch is Windows-only, `\r\n` only appears in HTTP code
  where it belongs, `open_browser` already used `open`, Discord IPC uses the
  Unix socket in `$TMPDIR` on macOS. `update.rs` is mac-ship's.

## Checks

At the last commit: `cargo fmt --all --check`; `cargo clippy --workspace
--all-targets -- -D warnings` for the host (Linux), `x86_64-pc-windows-gnu`,
`aarch64-apple-darwin`, `x86_64-apple-darwin`; `cargo test --workspace` on
Linux. The Linux and Windows CI jobs are green on the last commit.

**The `macos` CI job has not run.** On 2026-12-22 four attempts (two fresh
dispatches, two job reruns) were each dropped by GitHub after 15 minutes with
"The job was not acquired by Runner of type hosted even after multiple
attempts — capacity constraints, jobs targeting macOS arm64 runners may
experience longer queue times". No step executed, so the macOS test
`macos_hooks_start_update_and_stop`, the macOS build and the Intel check are
still pending. To run it: `gh workflow run ci.yml --ref feat/mac-app`, then
`gh run watch <id> --exit-status`; if the macOS job is cancelled again with
that annotation, `gh run rerun --job <job id>` (nothing is wrong with the
code). Compilation for both Apple targets is verified locally.

## Unverified — nobody pressed real keys on a real Mac

- **Media keys actually arriving.** The design follows the only configuration
  known to work for an unbundled terminal binary (spotify_player: an AppKit
  loop on the main thread, no window), but with `finishLaunching` +
  `CFRunLoopRunInMode` instead of `[NSApp run]`, and with the accessory
  policy. The CI test proves start/update/stop do not crash; it cannot press
  F8. If events do not arrive: try `[NSApp run]` (needs a posted event to
  stop), or the spotify_player `set_playback(Playing)` warm-up.
- **Now Playing card contents**, cover loading from the `.img`-extension cache
  file by `NSImage` (content sniffing is expected to work), position/scrubber.
- **osascript notifications** on a fresh machine: the Script Editor permission
  prompt flow, and whether macOS 26 changed it.
- **Image protocols** in each terminal, especially kitty placeholders surviving
  `term.clear()` on `force_redraw`, and thumbnails in Ghostty.
- **256-colour look** of the eight packs in Terminal.app ≤ 15; whether Tahoe's
  Terminal sets `COLORTERM`.
- **CoreAudio device switch** with real AirPods (same-rate swap, the 300 ms
  settle, the device-lost path), and that the CI runner has any output device
  at all (if not, the engine silently used the null output in the tests).
- **Soloist on Apple Silicon**: Gatekeeper behaviour after `xattr -d`, and
  whether the quarantine attribute is even set when the archive is extracted
  with `tar` from Terminal (it is when Safari extracts it).
- Intel Macs were only compile-checked (`x86_64-apple-darwin`, CI `cargo
  check`).
- SSH into a Mac: the heuristic skips AppKit; media keys are off there by
  design.

## Facts for the user docs

- **Terminals.** iTerm2, WezTerm (inline images), kitty, Ghostty (kitty
  graphics): full covers and thumbnails, 24-bit colour. Terminal.app: no
  images (block covers); 256 colours before macOS 26, 24-bit from macOS 26.
  Alacritty: block covers, 24-bit colour.
- **Keys.** Cmd is never used; Option is never needed (no "Use Option as
  Meta" setting required). Seek 30 s with `[` / `]`, page with `ctrl+d` /
  `ctrl+u`; Terminal.app's Home/End/PgUp/PgDn scroll the window, use `g`/`G`
  and the ctrl keys instead. Media keys F7/F8/F9 (or the Touch Bar), Control
  Center and AirPods work when `integrations.media_keys = true` (default); not
  over SSH.
- **Notifications** appear as "Script Editor" and must be allowed once in
  System Settings → Notifications (macOS 15+ asks the first time); no cover
  image. Turn off with `integrations.notifications = false`.
- **Files.** `~/Library/Application Support/navo/config.toml`, `navo.log`,
  `secrets.json` (tokens, mode 0600; not the Keychain), `spotify/soloist/`;
  covers in `~/Library/Caches/navo/covers/`. `NAVO_HOME` keeps everything in
  one folder.
- **Spotify Soloist**: Apple Silicon only (macOS 13+), download
  `soloist_release_osx_arm64.tar.gz`, extract, put `soloist` into
  `~/Library/Application Support/navo/spotify/soloist/` (or set
  `spotify.soloist_path`); navo clears the quarantine flag and sets the
  executable bit itself. Intel Macs: use `spotify.engine = "connect"` (remote
  control of the Spotify app). Builds expire after 90 days.
- **Gatekeeper and navo itself** (for mac-ship's install docs): an ad-hoc
  signed binary downloaded by a browser is quarantined; either
  `xattr -d com.apple.quarantine navo` or right-click → Open once, or install
  through `install.sh` / `curl | tar` which does not set the attribute.
- **Sound** follows the default output device when the new device has the
  same sample rate and channel count (AirPods ↔ built-in speakers on Apple
  Silicon); otherwise restart navo after switching.
- The Spotify visualizer is empty on macOS (as on Linux); Yandex has it.
