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
- `macos_runner` (dispatch only; default `macos-latest`) picks the runner for
  the macOS job: `macos-latest` and `macos-14` are arm64, `macos-15-intel`
  is x86_64. A tag push always uses `macos-latest`. The Intel choice exists
  because GitHub's arm64 pool dropped queued jobs four times in one evening
  (see "Verified in CI"); the Intel runner started within seconds each time.

The macOS job:

- `MACOSX_DEPLOYMENT_TARGET=11.0` for both targets. The smoke test asserts
  `minos 11.0` in `LC_BUILD_VERSION` with `otool`.
- `cargo build --release --locked -p navo --target aarch64-apple-darwin` and
  `--target x86_64-apple-darwin`; the Intel build is a cross-compile on the
  arm64 runner (Apple's toolchain has both SDK slices).
- `codesign -s - --force` then `codesign -v --verbose=2` on both binaries.
  Ad hoc only: there is no Developer ID, so Gatekeeper quarantines browser
  downloads (see Install below).
- Smoke test, by `uname -m`: on arm64 the Apple Silicon binary runs
  `--version` natively and, when `arch -x86_64 /usr/bin/true` works
  (Rosetta), the Intel binary runs too; on an Intel runner the Intel binary
  runs and the Apple Silicon one is checked with `lipo -info` and `otool`
  only. Every binary is checked for `minos 11.0` either way.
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
# when the arm64 pool keeps dropping the job:
gh workflow run release.yml --ref <branch> -f dry_run=true -f macos_runner=macos-15-intel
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

From the dry runs of `release.yml` on `feat/mac-ship` (run 51169459420 on
`macos-latest`, run 51184726363 on `macos-15-intel`) and `ci.yml` on the same
branch:

- `macos-latest` is an arm64 runner (`uname -m` = `arm64`) and **has
  Rosetta 2**: `arch -x86_64 /usr/bin/true` succeeds, and the Intel binary
  answered `navo 0.2.3` to `--version` under Rosetta. The arm64 binary ran
  natively. Both are "Non-fat" single-architecture files per `lipo -info`,
  both carry `platform 1` (macOS) and `minos 11.0`.
- `codesign -s - --force` and `codesign -v --verbose=2` passed on both.
- Both tarballs were packaged, served over a local `python3 -m http.server`
  and installed with `install.sh` on the runner; the installed copy answered
  `--version`, passed `codesign -v` and had no quarantine attribute.
- The Linux job ran the same install test with `sha256sum`.
- The `publish` job merged the Windows, Linux and macOS artifacts, wrote
  `SHA256SUMS.txt` with all five packages and uploaded the set as the
  `release-dry-run` artifact (see "Dry run artifact" below).
- On `macos-15-intel` (x86_64) the Intel binary ran natively, the Apple
  Silicon binary was checked structurally, signing passed for both, and the
  install test passed: `codesign -v` on the installed copy says "valid on
  disk" and "satisfies its Designated Requirement", no quarantine attribute.
- macOS arm64 runner capacity: GitHub dropped the queued arm64 job after
  15 minutes four times that evening ("The job was not acquired by Runner of
  type hosted even after multiple attempts", with a notice about macOS arm64
  capacity); one `gh run rerun <id> --failed` did get a runner. Expect this
  on release day: re-run the failed job, nothing is lost. The `ci.yml` macOS
  job (same label) got a runner within minutes both times.
- The arm64 dry run reached the install test with the pre-fix `install.sh`
  (the `${archive}…` bug below) and failed there; the fix was then verified on
  the Intel runner and on Linux. No arm64 run has yet passed the install test
  end to end, only because no arm64 runner was available afterwards. The
  script is the same on both; `/bin/sh` is bash 3.2 on both.
- A real `/bin/sh` on macOS is bash 3.2 in the C locale: `$archive…` (a
  variable directly followed by a multibyte character) was read as one
  variable name. `install.sh` braces such variables (`${archive}…`); keep
  doing that in new Russian messages.

Not green, and not in this change's scope: `ci.yml`'s macOS job fails in
`cargo test --workspace` on `navo-audio`'s `spectrum_peaks_at_440`
(`crates/navo-audio/tests/engine.rs:234`), which belongs to "mac-app".
Clippy, the build, `--version` and the Intel check in that job are fine, and
`cargo test -p navo` passes there. The same job on `main` (run 51167953640)
never got a runner, so this is the first time the test ran on a Mac.

## Dry run artifact

`release-dry-run` from run 51184726363, downloaded and checked on the dev box:

```
SHA256SUMS.txt
navo-0.2.3-aarch64-apple-darwin.tar.gz
navo-0.2.3-x86_64-apple-darwin.tar.gz
navo-0.2.3-x86_64-pc-windows-msvc.zip
navo-0.2.3-x86_64-unknown-linux-gnu.tar.gz
navo-setup-0.2.3-x64.exe
```

`sha256sum -c SHA256SUMS.txt` is OK for all five. Each tarball holds exactly
`navo-<ver>-<target>/` with `LICENSE`, `navo` (0755) and `README.md`; the
Linux one lists identically to the published v0.2.3 tarball. The Linux
tarball from the dry run was also installed on the dev box with
`tools/test-install.sh` and answered `navo 0.2.3`.

Why a tag push will publish all of this: a tag push runs the same five jobs
with `dry_run=false`; the only steps that differ are the `prepare` outputs
(`ref`/`version` from the tag instead of the commit and `Cargo.toml`) and the
last step of `publish`, which runs `gh release create`/`upload` exactly as the
0.2.3 workflow did, on a `dist/` whose content the dry run just checked.
`needs: [prepare, windows, linux, macos]` makes the macOS job mandatory, and
"Check the release set" refuses to continue if a package or its sum line is
missing.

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
- The Intel binary has only run under Rosetta on the arm64 runner, never on
  an Intel Mac.
