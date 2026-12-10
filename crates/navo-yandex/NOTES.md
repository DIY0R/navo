# navo-yandex — notes

Yandex Music provider. Public API: `YandexProvider::new(&Config) -> Result<Arc<Self>>`
plus `impl Provider`. Also `YandexProvider::with_token(&Config, Option<String>)`
— an instance that never touches the secret store (tests, examples, tools).

## Implemented

| Area | Endpoint(s) | Module |
|---|---|---|
| Login: device code | `oauth.yandex.ru/device/code`, `/token` (`grant_type=device_code`) | `auth.rs` |
| Login: manual token | `setup_fields()` → one optional secret field `token`; `apply_setup` validates via `/account/status` | `lib.rs` |
| Token refresh | `/token` `grant_type=refresh_token` — on 401 (once, then `NotLoggedIn`) and proactively in `auth_state` when < 1 day left | `client.rs` |
| Profile | `GET /account/status` (cached; `hasPlus` → "Яндекс Плюс") | `lib.rs` |
| Search | `GET /search?type=all` (≤ 20 per type) | |
| Likes | `GET /users/{uid}/likes/tracks` → `POST /tracks` (batches of 100, sequential); like/unlike `add-multiple` / `remove` | |
| Playlists | `/users/{uid}/playlists/list`, `/users/{owner}/playlists/{kind}` (id-only items are fetched via `/tracks`, order kept) | |
| Album / artist | `/albums/{id}/with-tracks` (volumes flattened, album used as fallback for cover), `/artists/{id}/tracks?page-size=50` | |
| Lyrics | `/tracks/{id}/lyrics?format=LRC|TEXT&timeStamp&sign` → `downloadUrl` | `lyrics.rs` |
| My Wave | `/rotor/session/new`, `/rotor/session/{id}/tracks`, `/rotor/session/{id}/feedback` | `wave.rs` |
| Play history | `POST /play-audio` (best effort, errors swallowed) | |
| Streaming | `/get-file-info` (encraw, AES-128-CTR) → legacy `/tracks/{id}/download-info` fallback | `stream.rs` |

Liked state: after `liked_tracks()` the provider remembers liked ids and marks
`Track::liked` in search / album / artist / playlist results. Wave tracks keep
their rotor `batchId` in `Track::extra` (used for feedback).

### Streaming details

* `open()` resolves the file, waits only for the **response headers** of the
  audio URL (so HTTP errors surface as `Err`), then a tokio task streams the body,
  decrypts and writes into `navo_core::progressive(content_length)`. It stops when
  `BufferWriter::write` returns false. Dropped connections are resumed with
  `Range: bytes=N-` (up to 4 retries, rotating through `urls[]`; a 200 reply
  is skipped forward). Failure → `writer.fail(…)`.
* Quality ladder: Lossless → `lossless, hq, nq`; High → `hq, nq`; Low → `nq, hq`.
  For each, first the codec list **without HE-AAC** (`flac,flac-mp4,aac-mp4,aac,mp3`),
  then the full list. Network / 401 / 429 abort the ladder; other errors fall through,
  finally to the legacy API.
* Signing (verified against MarshalX `get_file_info_sign`): message
  `ts + trackId + quality + codecs.join("") + transport`, HMAC-SHA256 with
  `kzqU4XhfCaY6B6JTHODeq5`, base64 standard, **last char dropped** (the `=`).
  Sent with `X-Yandex-Music-Client: YandexMusicDesktopAppWindows/5.95.0`.
* All other requests use `X-Yandex-Music-Client: YandexMusicAndroid/24023621`,
  exactly like MarshalX (its default header). Lyrics are signed with the Android
  key `p93jhgh689SBReK6ghtw62` over `numericTrackId + ts` (full base64, no trimming).
* Decryption: AES-128-CTR, key = hex `key`, 128-bit big-endian counter from zero
  (= Python `cryptography` `modes.CTR(bytes(16))`), seekable to any byte offset.
* Test vectors in `stream.rs` were produced with python3 `hmac`/`hashlib` and
  `openssl enc -aes-128-ctr`.

### Observed live (2026-12-10, from the Uzbek dev server, no token)

* `/search`, `/tracks`, `/albums/…/with-tracks`, `/artists/…/tracks`,
  `/users/…/playlists/{kind}` work anonymously (fixtures in `tests/fixtures/` are
  trimmed real responses).
* `/get-file-info` **works without a token** and returns `quality: "preview"`,
  `codec: mp3`, `transport: encraw` with a key — the live test decrypts it and finds
  an MP3 frame sync. A wrong signature gives HTTP 403
  `{"result":{"name":"track-download-info-error","message":"not-allowed"}}`.
* Legacy `download-info` XML now has `host = api.music.yandex.net` and a long
  opaque path; the classic md5 link still works (302 → strm.yandex.net, MP3 preview).
* `/device/code` returns `verification_url: https://ya.ru/device`; polling gives 400
  `authorization_pending`; an expired code gives 400 `invalid_grant` "Code has expired"
  (mapped to `LoginPoll::Expired`).
* `/tracks/{id}/lyrics` without a token: 401 `not-authenticated`.
* Not verified (no account available): anything needing a token — full-length /
  lossless files, likes, playlists list, rotor, play-audio, lyrics content. Shapes
  follow MarshalX v3.2.3.

## How to test

```sh
cargo test -p navo-yandex                     # unit tests + fixture parsing
cargo test -p navo-yandex --test live -- --ignored --test-threads=1          # anonymous live tests
YANDEX_TOKEN=… cargo test -p navo-yandex --test live -- --ignored --test-threads=1
cargo run -p navo-yandex --example ym_probe -- search metallica
NAVO_HOME=/tmp/navo cargo run -p navo-yandex --example ym_probe -- login
cargo run -p navo-yandex --example ym_probe -- open 90947898 lossless /tmp/x.flac
```

## Decisions / known gaps and risks

* `qr_url` = `verification_url` (`https://ya.ru/device`); the user still types
  `user_code`. No known URL that pre-fills the code.
* Without Plus the API serves 30 s previews (`quality == "preview"`); we play them and
  log a warning. `StreamInfo` has no field to flag "preview" to the UI (see requests).
* `auth_state`: a definitive 401 (after a refresh attempt) deletes the stored tokens;
  other errors (offline) keep the session and report a generic profile
  ("Яндекс Музыка") so the UI doesn't drop to the login screen.
* `WaveFeedback::Disliked` only sends the rotor `dislike` event (affects
  recommendations, doesn't add the track to the user's dislikes collection).
  `Liked` sends `like`; the UI should still call `set_liked` to change the library.
* Wave: `wave_next` sends the last 20 Yandex tracks of `recent` as the queue; an
  unknown/expired session is recreated transparently.
* `play-audio` `from` values are guesses modelled on official clients
  (`desktop_win-own_tracks-track-default`, `radio-mobile-user-onyourwave-default`).
* HE-AAC is only used when nothing else is offered; MP4 (`flac-mp4`, `aac-mp4`)
  relies on the engine's symphonia isomp4 support.
* The audio buffer is in memory (from `navo_core::progressive`): ~30–40 MB for a
  long FLAC track.
* Avatar URL is not provided (`/account/status` has no avatar id).
* Lyrics are skipped (`Ok(None)`) when the track says it has none — tracks built
  by hand must set `has_lyrics` / `has_synced_lyrics`.

## Requests for navo-core

* `StreamInfo` could carry a `preview: bool` (or a note string) so the UI can say
  "только 30-секундный фрагмент — нужна подписка Плюс".
* A small `navo_core::time::iso_now()` helper would avoid per-crate copies
  (this crate has its own in `time.rs`).
* `cargo clippy -p navo-yandex --all-targets -- -D warnings` currently fails inside
  navo-core (`clippy::should_implement_trait` on `Queue::next`, queue.rs:141). This
  crate is clean with `--no-deps`.
