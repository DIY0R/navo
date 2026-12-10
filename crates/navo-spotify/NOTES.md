# navo-spotify — notes

Spotify provider: Web API (catalog, library, login) + playback through
**Spotify Soloist** (default) or **Spotify Connect**. Lyrics via LRCLIB.

There was **no Spotify account** to test with. Everything network-facing was
written from the official docs (developer.spotify.com, read 2026-12-10) and
spotatui's Soloist engine, and is covered by tests against fake local servers
only. See "Untested" below.

## Public API

```rust
SpotifyProvider::new(&Config) -> Result<Arc<SpotifyProvider>>
SpotifyProvider::soloist_status(&self) -> SoloistStatus
SpotifyProvider::soloist_wait_paired(&self, timeout) -> Result<()>   // pairing step for the UI
SpotifyProvider::shutdown(&self)        // pause + deactivate + kill soloist; call on exit
SpotifyProvider::engine(&self) -> SpotifyEngine
impl Provider for SpotifyProvider

enum SoloistStatus { Missing { download_page }, NeedsKey { path }, Found { path },
                     NotPaired { path, pid }, Ready { path, pid }, Failed { path, message } }

navo_spotify::lrclib::{LrcLib, LyricsQuery}   // reusable by other providers
```

## Modules

| file | what |
|---|---|
| `pkce.rs` | S256 verifier/challenge, random state (RFC 7636 test vector) |
| `callback.rs` | one-shot loopback listener `http://127.0.0.1:{port}/callback`, checks `state`, answers a small dark HTML page "Готово — можно вернуться в терминал"; ignores favicon / wrong state |
| `auth.rs` | authorize URL, code exchange, refresh behind a tokio mutex (one refresh for concurrent callers), 401 → forced refresh once, `invalid_grant` → tokens deleted → `Error::NotLoggedIn`; `invalid_client` → `NeedsSetup`; 5xx/network keep tokens |
| `store.rs` | secrets: `spotify.refresh_token`, `spotify.access_token`, `spotify.expires_at` (unix secs), `spotify.soloist_key`; in-memory store for tests |
| `api.rs` | Web API client: bearer, 401 refresh+retry, 429 honours `Retry-After` ≤ 5 s once then `Error::RateLimited`, error mapping (`PREMIUM_REQUIRED` → `SubscriptionRequired`, "user may not be registered" → `NeedsSetup`, 404 → `NotFound`), paging (follows `next`, cap 200 pages) |
| `dto.rs` | lenient serde DTOs (nulls / malformed list entries skipped) → navo model |
| `lrclib.rs` | `GET /api/get` with `track_name, artist_name, album_name, duration`; synced → `Lyrics::from_lrc(…, "LRCLIB")`, else plain, 404 → `None` |
| `soloist/` | `process.rs` (find / spawn / log parsing / port), `protocol.rs` (WS messages), `link.rs` (WS connection, live state, event → `ExternalEvent`), `mod.rs` (`SoloistManager`, `SoloistPlayback`) |
| `connect.rs` | `ConnectPlayback` over `/me/player/*` |

## Web API (Development Mode, Feb/Mar 2026)

* Search: `GET /search?type=track,album,artist,playlist&limit=10` (max is 10 now).
* Liked: `GET /me/tracks?limit=50` paginated (still available). Like / unlike:
  `PUT` / `DELETE /me/library?uris=spotify:track:…` (the `/me/tracks` PUT/DELETE were removed).
* Playlists: `GET /me/playlists?limit=50` paginated; track count from `items.total`
  (fallback `tracks.total`). `tracks_available = owner.id == me.id` — only own
  playlists return items in dev mode. `playlist_tracks` on a non-own playlist
  returns `Error::Api("Spotify показывает треки только ваших собственных плейлистов")`
  without a request. Collaborative playlists you don't own are treated as
  not-available (unclear in docs).
* Playlist items: `GET /playlists/{id}/items?limit=100&additional_types=track`,
  track taken from `item` (fallback deprecated `track`); episodes / local files skipped.
* Album tracks: `GET /albums/{id}` (cover + first page) then `tracks.next` pages.
* **Artist tracks**: `/artists/{id}/top-tracks` was removed. We take
  `GET /artists/{id}/albums?include_groups=album,single&limit=10`, read the first
  5 albums and keep tracks where the artist is credited, de-duplicated by title,
  max 50. Up to 6 requests; order is "newest releases first", not popularity.
* `/me`: `product`, `email`, `country` were removed → `subscription` is `None`
  unless `product` reappears. `display_name` may be null → falls back to id.
* `Track.has_lyrics` is set to `true` (unknown until LRCLIB is asked) so the UI tries.
* `Track.extra` = `spotify:track:{id}`.

## Login

`begin_login` → PKCE + state, listener on `127.0.0.1:{config.spotify.redirect_port}`
(default 43821), returns `LoginFlow::Browser { url, hint }`. `poll_login` → `Pending`
until the redirect arrives, then exchanges the code, stores tokens, loads `/me`.
Listener gives up after 10 min (`Expired`). `error=access_denied` → `Denied`.
Refresh tokens die 6 months after login → `invalid_grant` → `NotLoggedIn`.

Setup fields: `client_id` (required, 16–64 alnum; changing it clears tokens),
`soloist_key` (secret; optional when engine = Connect; empty / mask = keep),
`soloist_path` (optional, file or folder). `client_id` / `soloist_path` are written
via `Config::load → modify → save`, the key to secrets.

## Soloist engine

* Binary: `config.spotify.soloist_path` (file or folder) else
  `<data>/spotify/soloist/soloist.exe`. Not downloaded automatically (binaries may
  not be redistributed; the user downloads from the Spotify dashboard page).
* Spawn: `soloist -n <device_name> -k <key> -D <data>/spotify/soloist/data -C <cache>/soloist -z 1024 [-i <vol>] -w 127.0.0.1:0 -v`,
  stdin null, stdout/stderr piped into `tracing` (target `soloist`, key redacted),
  `kill_on_drop`, Windows `CREATE_NO_WINDOW`. Stale `ws.port`/`ws.addr` are removed
  first. A Soloist orphaned by a crashed navo is killed only if `soloist.pid`
  equals the pid navo recorded in `navo-child.pid`.
* Port: from the log line `websocket server listening on 127.0.0.1:N` or from
  `<data>/ws.port` (20 s timeout). Exit code 10 / "build expired" → `NeedsSetup`
  (download a new build), "login failed" → `NeedsSetup` (bad key).
* **Pairing**: there is no separate step — the daemon itself advertises over mDNS;
  the user selects the device once in an official Spotify app on the same network
  and Soloist stores the session in its data dir. While `auth_state.logged_in` is
  false, `open`/`play` return `NeedsSetup("откройте Spotify … выберите устройство «navo» …")`
  and the process keeps running so pairing can happen; `soloist_wait_paired(timeout)`
  lets the UI wait for it. (`--pair` exists but is not needed; not used.)
* WS: `ws://127.0.0.1:{port}`, one connection, reconnect every 300 ms (gives up after
  20 failures → `Error` event). Commands are flat JSON
  `{"type":"command","command":"…",…}`.
  `play(pos)`: `activate` (if not active) → `play {uri: spotify:track:ID}`; WS
  `play` has no position, so a non-zero position is sent as `seek` once Soloist
  reports our track (`track_changed`). `pause`, `resume` = `play` without uri,
  `seek`, `set_volume` 0–100, `stop` = pause + release.
* Events → `ExternalEvent`: `playback_changed`/`playback_state` → `Playing`/`Paused`,
  `position_sync` (+ a 500 ms ticker while playing, interpolated from the anchor) →
  `Position`, `error` → `Error`.
  **End of track is a heuristic** (Soloist has no end event): our uri was current
  and then (a) `track_changed` to another uri (autoplay) → `Ended` + `pause`,
  (b) status `idle`, or (c) `paused` within 1.5 s of the duration.
* Only the most recent handle that called `play` is "active"; older handles'
  commands are no-ops (pause/seek) so a late call from the engine can't disturb
  the next track.
* `audio_pid()` = soloist pid (for the loopback visualizer).
* `SoloistStatus` for the UI / doctor: Missing / NeedsKey / Found / NotPaired / Ready / Failed.

## Connect engine

`open` checks the token; `play(pos)` chooses the active device, else the first
`Computer`, else any unrestricted one (none → `NeedsSetup("откройте приложение Spotify …")`),
then `PUT /me/player/play?device_id=… {"uris":[…],"position_ms":…}` (on 404 picks the
device again once). Pause / resume / seek / volume via the player endpoints
(volume refusals are ignored). Polls `GET /me/player` every second → `Playing` /
`Paused` / `Position`; `Ended` when the item changes to another track (then pauses
the device to stop autoplay), when nothing plays any more, when it stops near
the end, or when it jumps back to 0 near the end while playing (repeat-one).
No `Playing` within 10 s → `Error`. Needs Premium (player endpoints return
`PREMIUM_REQUIRED` → `SubscriptionRequired`).

## Tests

```
cargo test -p navo-spotify                       # offline
cargo test -p navo-spotify -- --ignored lrclib_live   # needs network
```

* PKCE: RFC 7636 appendix B vector.
* OAuth callback: parse + end-to-end with a real loopback request.
* Tokens: refresh on expiry, rotated refresh token stored, `invalid_grant` logs out,
  5xx keeps tokens, code exchange form, authorize URL params — fake HTTP server.
* Web API: fixtures in `tests/fixtures/` modelled on the reference examples
  (search, me, saved tracks with paging, playlists, playlist items with
  `item`/`track`/episode/local, album + track pages, artist albums, devices,
  player, 204), 429 retry / give up, 401 → refresh → retry, error mapping.
* Soloist: protocol JSON (commands + documented events), log-line parsing,
  live-state end-of-track logic, a full play/seek/volume/pause/resume/end/handover
  session against a fake WebSocket server, pairing wait, and (unix) spawning a
  fake `soloist` script that prints the port line.
* LRCLIB: parsing; live test `#[ignore]`.

## Untested / risks

* Nothing has run against real Spotify or a real Soloist binary.
* Soloist's track-end detection is heuristic (see above). If `play {uri}` of a single
  track does not trigger autoplay and Soloist stops in some other state, the
  engine might not get `Ended`; spotatui reports the same gap.
* WS `play` + immediate `seek` (position restore) depends on `track_changed` arriving
  for our uri; replaying the already-loaded uri is handled via `playback_changed`.
* The orphan kill / Windows Job Object: spotatui uses a Job Object so Soloist dies
  if navo is hard-killed; we only use `kill_on_drop` + `shutdown()` (no
  `windows-sys` dependency). A hard-killed navo leaves Soloist running until the next
  start kills it via the pid files.
* Log-line formats (port, device id, "waiting for login", "login failed") come from
  spotatui's parser, not from Spotify docs; `ws.port` is the documented fallback.
* Whether `/me/playlists` items for non-own playlists are omitted or 403 is unclear
  in docs; we never request them.
* `GET /albums/{id}` and `/artists/{id}/albums` are documented as still available;
  their `limit` maximum after the migration is unverified (we use 10 for artist albums).
* Device type `"Computer"` string casing per docs; matched case-insensitively.
* Quality is ignored (Soloist / Spotify app choose the bitrate). `lossless: true` in
  capabilities as requested (Spotify Lossless exists for Premium); not controllable.

## Requests for navo-core

1. `Provider::shutdown()` (async, default no-op) so the binary can stop Soloist
   cleanly on exit without knowing the concrete type. For now call
   `SpotifyProvider::shutdown()` directly (the child also dies via `kill_on_drop`
   when the provider is dropped).
2. A way for the UI to show a "pairing" state for a provider (e.g.
   `AuthState::NeedsPairing { message }` or `LoginFlow::Pairing { device_name }`),
   instead of reporting it via `Error::NeedsSetup` from `open`.
3. `ExternalEvent::TrackInfo { cover_url, … }` would let Soloist pass the cover
   URLs it already sends.
