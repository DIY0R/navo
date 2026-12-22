# macOS release notes for developers

How navo is built, packaged, installed and updated on macOS, how to rehearse a
release without a tag, and what is still unverified. Written by the "mac-ship"
agent; the app side (media keys, covers, colours, audio, Soloist, doctor) is
"mac-app"'s and is not covered here.

## Pipeline (`.github/workflows/release.yml`)

Jobs:

| Job | Runner | What |
|---|---|---|
| `prepare` | ubuntu | Resolves `ref`, `tag`, `version`, `dry_run` for everything else |
| `windows` | windows-latest | Unchanged: zip and Inno Setup installer |
| `linux` | ubuntu-latest | Release build, `tools/package-unix.sh`, `tools/test-install.sh` |
| `macos` | macos-latest (arm64) | Two release builds, ad-hoc signing, smoke test, packaging, install test |
| `publish` | ubuntu | Merges artifacts, writes `SHA256SUMS.txt`, checks the set, creates or updates the GitHub release |

How `prepare` decides:

- **Tag push `v*`** (the normal release): `ref = tag`, `version = tag without v`,
  `dry_run = false`. This is the same behaviour as before: every job checks out
  the tag, builds `--release --locked`, and `publish` uploads to the release
  named by the tag, with `docs/releases/<tag>.md` as notes when it exists.
- **`workflow_dispatch` with `tag`**: same as a tag push for that tag.
- **`workflow_dispatch` with `dry_run`**: `ref = the dispatched commit`,
  `version` read from `[workspace.package] version` in `Cargo.toml`,
  `dry_run = true`. Everything builds and packages exactly as for a release,
  `publish` still merges the artifacts and writes `SHA256SUMS.txt` and checks
  that all five packages are present and listed, but instead of touching GitHub
  releases it uploads the whole set as the `release-dry-run` artifact.
- Dispatch with neither fails in `prepare` with a message.

The macOS job:

- `MACOSX_DEPLOYMENT_TARGET=11.0` for both targets. The smoke test asserts
  `minos 11.0` in `LC_BUILD_VERSION` with `otool`.
- `cargo build --release --locked -p navo --target aarch64-apple-darwin` and
  `--target x86_64-apple-darwin`; the Intel build is a cross-compile on the
  arm64 runner (Apple's toolchain has both SDK slices).
- `codesign -s - --force` then `codesign -v --verbose=2` on both binaries.
  Ad hoc only: there is no Developer ID, so Gatekeeper quarantines browser
  downloads (see Install below).
- Smoke test: the arm64 binary runs `--version`. For Intel the step tries
  `arch -x86_64 /usr/bin/true`; when Rosetta is present it runs the Intel
  binary too, otherwise it reports that only `lipo -info` and `otool` checked
  it. See "Verified in CI" below for what the runner actually had.
- `tools/package-unix.sh <target> <version>` for both targets, then
  `tools/test-install.sh <version> dist` (below), then upload as `macos`.

`tools/package-unix.sh` is the one place that knows the tarball layout:
`dist/navo-<ver>-<target>.tar.gz` containing `navo-<ver>-<target>/` with
`navo`, `LICENSE`, `README.md`. The Linux job uses the same script, so the Linux
tarball keeps the layout of 0.2.x byte for byte in structure (names, folder,
three files, mode 755 on `navo`). On macOS the script sets `COPYFILE_DISABLE=1`
so bsdtar does not add `._*` AppleDouble entries.

Package names in a release:

```
navo-setup-<ver>-x64.exe
navo-<ver>-x86_64-pc-windows-msvc.zip
navo-<ver>-x86_64-unknown-linux-gnu.tar.gz
navo-<ver>-aarch64-apple-darwin.tar.gz
navo-<ver>-x86_64-apple-darwin.tar.gz
SHA256SUMS.txt
```

`publish` fails if any of the five is missing from `dist/` or from
`SHA256SUMS.txt`, so a half-built release cannot be published.

## Dry run

```
gh workflow run release.yml --ref <branch> -f dry_run=true
gh run list --workflow=release.yml --branch <branch> -L 3
gh run watch <id> --exit-status
gh run download <id> -n release-dry-run -D /tmp/navo-dry
```

`/tmp/navo-dry` then holds the exact set a tag push would publish, including
`SHA256SUMS.txt`. The per-job artifacts (`windows`, `linux`, `macos`) are
uploaded too.

## `navo update` on macOS (`crates/navo/src/update.rs`)

- `archive_name_for(version, os, arch)` maps `std::env::consts::{OS, ARCH}` to
  the package name: Windows and Linux stay x86_64 only, macOS gets
  `aarch64-apple-darwin` or `x86_64-apple-darwin`. Anything else (Linux on ARM,
  for example) is an error with a Russian message instead of the old
  "x86_64 only" check. Unit test `archive_names` covers all of it.
- Extraction is the same tar.gz path as Linux (`extract_binary`, `cfg(not(windows))`).
- Replacement: the new binary is written to `.navo.new` next to the old one,
  gets mode 755, is run with `--version`, and then `std::fs::rename`d over the
  old path. The old file is never opened for writing. This matters on macOS:
  the kernel caches the code signature per inode, and writing into a signed,
  running binary gets the process killed (`SIGKILL`, "code signature invalid").
  A rename replaces the directory entry, the old inode stays intact for the
  running process.
- A navo running under Rosetta reports `ARCH == "x86_64"` and so updates to
  the Intel build it was installed from. That is consistent, if not optimal.
- `target_exe` canonicalises symlinks, so a `~/.local/bin/navo` symlink to
  somewhere else updates the real file.

## `install.sh`

POSIX `sh`, no bashisms, clean under `shellcheck -s sh` (0.10.0, installed to
`~/.local/bin` from the static release for the check). Messages in Russian in
the style of `install.ps1`.

What it does:

1. OS from `uname -s` (`Darwin`, `Linux`; anything else fails with a pointer
   to `install.ps1`), arch from `uname -m` (`arm64`/`aarch64` → `aarch64`,
   `x86_64`/`amd64` → `x86_64`). Linux on ARM fails: there is no build.
2. Latest tag from the GitHub API (`tag_name` is pulled out with `sed`, no
   `jq`), unless `NAVO_VERSION` is set.
3. Downloads `navo-<ver>-<target>.tar.gz` and `SHA256SUMS.txt` from
   `https://github.com/DIY0R/navo/releases/download/<tag>` (or
   `NAVO_BASE_URL`). A missing tarball is reported as "no build for this
   platform in release X" and exits 1.
4. Checks the sum with `shasum -a 256` (macOS) or `sha256sum` (Linux).
5. Copies `navo` to `<dir>/.navo.new`, `chmod 755`, removes
   `com.apple.quarantine` (errors ignored), then `mv -f` over `<dir>/navo`:
   the same rename-only rule as `navo update`.
6. Runs `<dir>/navo --version` as a sanity check.
7. If `<dir>` is not in `PATH`, prints the `export PATH=...` line with
   `$HOME` kept symbolic and names `~/.zprofile` (macOS) or
   `~/.profile`/`~/.bashrc` (Linux).

Test hooks:

| Variable | Meaning |
|---|---|
| `NAVO_INSTALL_DIR` | Install folder, default `~/.local/bin` (documented for users too) |
| `NAVO_VERSION` | Skip the API call and install this version (`0.3.0` or `v0.3.0`) |
| `NAVO_BASE_URL` | Base URL that holds the tarball and `SHA256SUMS.txt` |

`tools/test-install.sh <version> [dist]` is what CI runs on both the Linux
and the macOS job: it writes a temporary `SHA256SUMS.txt` into `dist/`, serves
`dist/` with `python3 -m http.server` on a free port, runs `install.sh` with the
three hooks into a temp folder, checks that `navo --version` contains the
version, and on macOS also `codesign -v`s the installed copy and asserts it has
no quarantine attribute. It deletes the temporary sums file afterwards so the
uploaded artifact holds only the packages (`publish` writes the real one).

Locally on Linux the script was exercised against a fake tarball: happy path,
wrong sum, missing build, folder already on PATH.

## Docs

- READMEs (EN, RU, UZ): tagline and badge, an Install section split into
  Windows / macOS / Linux, macOS file paths, tokens note in Privacy.
- Site: `install.html` ×3 got a `macos` section (one-liner, tarball choice,
  PATH, Gatekeeper note, update/uninstall); requirements, lead, meta
  descriptions, hero copy, download button, index install panel (new `macOS`
  tab) and the footer status line in `_tools/stamp.py` now say Windows, macOS
  and Linux. `stamp.py` was re-run; pages were rendered with the headless
  shell and checked by eye.
- `docs/releases/v0.3.0.md` draft with `<!-- mac-app: ... -->` placeholders.

## Decisions

- Install folder `~/.local/bin`, not `/usr/local/bin`: no `sudo`, matches the
  Linux convention, and `navo update` can write there.
- One `install.sh` for macOS and Linux rather than a macOS-only script.
- Dry run as a `workflow_dispatch` input rather than a separate workflow, so
  the rehearsal runs the very same jobs that a tag runs.
- `publish` does the merge and checksum step in dry runs too, so the dry run
  checks `SHA256SUMS.txt` and the full set, not only the builds.
- The install test runs on real releases too, not only dry runs. It takes a
  few seconds and would stop a release whose tarball cannot be installed.
- Version in dry runs comes from `Cargo.toml`, so the names look exactly like
  release names (`navo-0.2.3-…` until the lead bumps the version).
- No `brew` formula or cask in this change.

## Verified in CI

(filled in from the dry run on `feat/mac-ship`; see the summary at the end
of this file)

## Unverified

- No real Mac was available. Every macOS fact here comes from the GitHub
  runner (macos-latest, arm64) and from reading; nobody has yet run the
  one-liner on a personal Mac with a browser-downloaded tarball to see the
  Gatekeeper dialog and the `xattr` fix in person.
- `navo update` end to end on macOS (download from a real release, rename
  over a running copy) needs a published 0.3.0 and a Mac. The unit tests
  cover the names; the rename path is shared with Linux and unchanged.
- macOS 11 itself: the binaries carry `minos 11.0` and nothing in the
  pipeline needs anything newer, but the runner is a current macOS and no
  Big Sur machine ran them.
- Intel binary execution: see "Verified in CI" for whether the runner had
  Rosetta. If it did not, the Intel build was checked only structurally
  (`lipo`, `otool`, `codesign -v`).
