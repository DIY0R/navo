# navo — guide for coding agents

navo is a terminal music player for Windows Terminal that plays Yandex Music and
Spotify. Rust workspace, edition 2024.

| Crate | What |
|---|---|
| `navo-core` | Shared contract: model, `Provider`, `PlayerControl`, progressive buffer, queue, config, paths, secrets, platform hooks. **Owned by the lead — do not edit.** Read it first. |
| `navo-yandex` | Yandex Music provider |
| `navo-spotify` | Spotify provider (Web API + Soloist / Connect playback) |
| `navo-audio` | Playback engine implementing `PlayerControl` |
| `navo-platform` | Media keys (SMTC), Discord Rich Presence, toasts — implements `PlatformHooks` |
| `navo-tui` | The UI (ratatui) |
| `navo` | The binary |

Primary target: Windows 10/11 x86_64 inside Windows Terminal. Everything must also
compile and test on Linux (dev server, CI).

## Rules

- Work only inside the crate(s) assigned to you. Never edit `navo-core` or other
  agents' crates. If the contract lacks something, add it to your crate's
  `NOTES.md` under "Requests for navo-core" and work around it locally.
- Add dependencies with `cargo add -p <crate> <dep>` so the latest version is
  pinned. Check docs.rs for the current API of each crate — many crates changed
  in 2025–2026 and your memory may be outdated.
- Build environment (already exported): `CARGO_TARGET_DIR=/mnt/hdd/navo-target`
  is shared by several agents, so "Blocking waiting for file lock" is normal —
  wait. `CARGO_BUILD_JOBS=4`.
- The server has 7 GB RAM and runs other jobs: never build `--release`, never
  raise the job count, never run two cargo commands at once.
- Commands: `cargo check -p <crate>`, `cargo clippy -p <crate> --all-targets -- -D warnings`,
  `cargo test -p <crate>`, `cargo fmt -p <crate>`. Before you finish also run
  `cargo check -p <crate> --target x86_64-pc-windows-gnu` (mingw is installed).
- HTTP: `reqwest` with `default-features = false` and `native-tls` (no
  rustls / ring / aws-lc — keeps the Windows build free of C toolchains).
  Async: tokio. Logging: `tracing` only — never print to stdout/stderr from
  library code, it corrupts the TUI.
- No `unwrap()`/`expect()` on network or user data, no panics in library code.
  Map failures to `navo_core::Error` (its messages are user facing, Russian).
- UI strings are Russian. Code, comments, docs for developers and commit
  messages are English.
- Tests that need the network are `#[ignore]` and say how to run them.

## Git

- You work in your own git worktree on your own branch. Commit in small logical
  steps with Conventional Commit messages: `feat(yandex): …`, `fix(audio): …`,
  `test(tui): …`.
- **Never add `Co-Authored-By`, "Generated with Claude" or any AI attribution to
  commits.** The author identity is preconfigured; don't change git config.
- Don't push, merge or rebase. The lead integrates the branches.

## When you are done

Write `crates/<crate>/NOTES.md`: what is implemented, how to test it, known gaps
and risks, requests for `navo-core`. Commit it, then finish with a short summary.
