# navo-platform — notes

OS integration implementing `navo_core::PlatformHooks`.

```rust
let hooks = navo_platform::create(&config.integrations, AppIdentity { name: "navo", aumid: "DIY0R.navo" });
hooks.update(&now_playing);        // on track/state change and seek
hooks.track_changed(&track, cover); // shows a (debounced) toast
for key in hooks.poll_keys() { … }  // media keys → MediaKey
hooks.shutdown();                   // clears Discord presence (waits ≤ 0.5 s)
```

## What is implemented

* **Threading.** `update`, `track_changed` and `poll_keys` are cheap. The
  first two send a message to the `navo-platform` worker thread, and
  `poll_keys` drains a mutex-protected queue capped at 64 keys. The worker
  does the Discord IPC and the toasts, and forwards updates to the SMTC
  thread. When every integration is off (or none is available on this OS),
  `create` returns `NoPlatform`.
* **SMTC** (Windows, `cfg.media_keys`) uses souvlaki 0.9. A hidden top-level
  window is created on a dedicated `navo-smtc` thread, which pumps messages
  (`PeekMessageW`) every ≤ 30 ms between updates, the same approach as
  spotify-player. Metadata (title + version, artists, album, duration, cover)
  is only re-sent when the track or cover changes; the playback state and
  progress are sent on every update. `Loading` counts as Playing.
  * Cover: souvlaki's Windows backend strips `file://` and passes the rest to
    `StorageFile::GetFileFromPathAsync`. So we send `file://` + the *native*
    absolute path (`file://C:\…\cover.jpg`), **not** an RFC 8089
    `file:///C:/…` URL, which would break.
  * Event mapping (`keys::map_control`, unit-tested): Play/Pause/Toggle/Next/
    Previous/Stop map 1:1. `Seek(dir)` → `SeekBy(±10)`. `SeekBy(dir, d)` →
    `SeekBy(±round(d), at least 1 s)`. `SetPosition` → `SeekTo`. Volume,
    shuffle, open-URI, raise and quit are ignored.
* **Toasts** (Windows, `cfg.notifications`) use tauri-winrt-notification 0.8:
  the full title, artists and album, with the cover as the app-logo override,
  a short duration and no sound. Debounced: a toast shows only after the
  track has been current for 1.5 s, so quick skipping produces only the
  final one. `Stopped` cancels it.
  * AUMID: if `%APPDATA%` or `%ProgramData%\Microsoft\Windows\Start
    Menu\Programs\navo.lnk` (or `…\Programs\navo\navo.lnk`) exists, toasts use
    `app.aumid`. Otherwise they use `Toast::POWERSHELL_APP_ID`, so they still
    appear, attributed to PowerShell. **The installer must create the
    shortcut with `System.AppUserModel.ID = DIY0R.navo` and the name
    `navo.lnk`.**
* **Discord Rich Presence** (all OSes; `cfg.discord` plus an app id) uses
  discord-rich-presence 1.1.
  * Activity type `Listening`, with `status_display_type = Details` so the
    member list shows the track title. details = title, state = artists
    (prefixed "⏸ " when paused), large image = the track's `cover_url`
    (http/https), large text = album. Timestamps (start/end in ms) only
    while playing.
  * External image URLs: Discord accepts a plain https URL in `large_image`
    for RPC activities and proxies it through `mp:external/…`. This is how
    other music presences show album art. It wasn't verified against a live
    client here, so check it on Windows. If it doesn't work, register an
    asset named e.g. `navo` and fall back to it.
  * Fields are padded/truncated to Discord's 2..=128 chars (padding uses
    U+2800, which Discord does not trim).
  * Connection is lazy: it connects on the first activity and on failure
    retries after 20 s, silently (debug log). Updates are rate-limited to one
    per 4 s and only sent when the content changes, ignoring timestamp drift
    of 2 s or less (Discord allows about 5 updates per 20 s). `Stopped`
    clears the activity.
  * Without `discord_app_id`, `BUILTIN_DISCORD_APP_ID` is used, which is
    `None` for now. **Register a Discord application "navo" and put its id
    there.**
* **Linux/macOS**: Discord only. MPRIS was skipped, because souvlaki's MPRIS
  backend needs libdbus or zbus; toasts would need notify-rust.

## Tests

```
cargo test -p navo-platform
cargo clippy -p navo-platform --no-deps --all-targets -- -D warnings
cargo clippy -p navo-platform --no-deps --all-targets --target x86_64-pc-windows-gnu -- -D warnings
```

(`--no-deps`: without it clippy also lints navo-core, which currently fails
on `Queue::next`. See the requests below.)

Unit tests cover the key mapping, the key queue bound, the debouncer
(quick skips → only the last fires), the activity model (timestamps,
pause, field limits, drift tolerance), cover URLs and `create`, which
returns quickly with Discord absent.

Manual Windows checks:
1. Media keys and the volume flyout show the title, artist and cover.
2. Lock screen controls.
3. A toast on track change, none while skipping quickly.
4. Discord shows "Listening to navo" with cover and progress.

## Known gaps / risks

* None of the Windows paths could be run on the dev server; they are only
  compile- and clippy-checked for `x86_64-pc-windows-gnu`.
* SMTC through a hidden window works for console apps in spotify-player.
  Windows Terminal itself owns the console window, so we deliberately don't
  use `GetConsoleWindow()`.
* Toast clicks do nothing (no activation handler).
* The shortcut detection is a heuristic. A shortcut with a different name
  that still carries the AUMID won't be detected (it falls back to
  PowerShell's AUMID).

## Requests for navo-core

* `Queue::next` in navo-core triggers `clippy::should_implement_trait`, which
  makes `cargo clippy -p <any crate> -- -D warnings` fail without
  `--no-deps`.
* `NoPlatform` isn't re-exported at the crate root (only
  `navo_core::platform::NoPlatform`). Not a problem, but worth noting for
  consistency with the other re-exports.
