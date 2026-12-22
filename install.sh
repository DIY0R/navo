#!/bin/sh
# navo — установка одной командой на macOS и Linux:
#   curl -fsSL https://raw.githubusercontent.com/DIY0R/navo/main/install.sh | sh
# Ставит последнюю версию в ~/.local/bin/navo (или в $NAVO_INSTALL_DIR),
# сверяет архив с SHA256SUMS.txt и снимает карантин macOS. Права администратора не нужны.
#
# Переменные для тестов и необычных случаев:
#   NAVO_INSTALL_DIR  папка для navo (по умолчанию ~/.local/bin)
#   NAVO_VERSION      версия вместо последнего релиза, например 0.3.0 или v0.3.0
#   NAVO_BASE_URL     откуда брать архив и SHA256SUMS.txt вместо GitHub Releases
set -eu

repo='DIY0R/navo'
dest=${NAVO_INSTALL_DIR:-"$HOME/.local/bin"}

say() { printf '  %s\n' "$1"; }
fail() { printf '  Ошибка: %s\n' "$1" >&2; exit 1; }

case $(uname -s) in
    Darwin) os='apple-darwin' ;;
    Linux) os='unknown-linux-gnu' ;;
    *) fail "эта команда для macOS и Linux; для Windows: irm https://raw.githubusercontent.com/$repo/main/install.ps1 | iex" ;;
esac
case $(uname -m) in
    arm64 | aarch64) arch='aarch64' ;;
    x86_64 | amd64) arch='x86_64' ;;
    *) fail "нет готовой сборки для $(uname -m) ($(uname -s)), соберите navo из исходников" ;;
esac
target="$arch-$os"
if [ "$target" = 'aarch64-unknown-linux-gnu' ]; then
    fail 'для Linux на ARM готовой сборки нет, соберите navo из исходников'
fi

command -v curl >/dev/null 2>&1 || fail 'нужен curl'
command -v tar >/dev/null 2>&1 || fail 'нужен tar'
if command -v shasum >/dev/null 2>&1; then
    sha256() { shasum -a 256 "$1" | cut -d' ' -f1; }
elif command -v sha256sum >/dev/null 2>&1; then
    sha256() { sha256sum "$1" | cut -d' ' -f1; }
else
    fail 'нужен shasum или sha256sum'
fi

# quiet: the caller prints its own message when a download fails
fetch() { curl -fsL --retry 2 -A 'navo-installer' -o "$2" "$1"; }

tmp=$(mktemp -d "${TMPDIR:-/tmp}/navo-install.XXXXXX")
trap 'rm -rf "$tmp"' EXIT INT TERM

printf '\n'
say 'navo — ищу последнюю версию…'
if [ -n "${NAVO_VERSION:-}" ]; then
    tag="v${NAVO_VERSION#v}"
else
    api="https://api.github.com/repos/$repo/releases/latest"
    curl -fsSL -A 'navo-installer' -H 'Accept: application/vnd.github+json' -o "$tmp/release.json" "$api" \
        || fail 'GitHub не отвечает'
    tag=$(tr -d '\r' <"$tmp/release.json" | sed -n 's/.*"tag_name":[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)
    [ -n "$tag" ] || fail 'не удалось узнать номер последнего релиза'
fi
version=${tag#v}
base=${NAVO_BASE_URL:-"https://github.com/$repo/releases/download/$tag"}
name="navo-$version-$target"
archive="$name.tar.gz"

say "Скачиваю ${archive}…"
fetch "$base/$archive" "$tmp/$archive" \
    || fail "в релизе $tag нет сборки для $target ($(uname -s), $(uname -m))"

say 'Проверяю контрольную сумму…'
fetch "$base/SHA256SUMS.txt" "$tmp/SHA256SUMS.txt" || fail "в релизе $tag нет SHA256SUMS.txt"
expected=$(tr -d '\r' <"$tmp/SHA256SUMS.txt" | awk -v f="$archive" '$2 == f || $2 == "*" f { print tolower($1); exit }')
[ -n "$expected" ] || fail "в SHA256SUMS.txt нет строки для $archive"
actual=$(sha256 "$tmp/$archive")
[ "$expected" = "$actual" ] || fail 'контрольная сумма не совпала, установка остановлена.'
say 'Контрольная сумма совпала.'

tar -xzf "$tmp/$archive" -C "$tmp" || fail 'архив повреждён'
[ -f "$tmp/$name/navo" ] || fail 'в архиве нет navo'

mkdir -p "$dest" || fail "не удалось создать папку $dest"
# A new file next to the old one, then rename: macOS caches code signatures
# per inode, so the old binary is never written into (a running navo survives).
new="$dest/.navo.new"
cp "$tmp/$name/navo" "$new" || fail "нет прав на запись в $dest"
chmod 755 "$new"
if [ "$os" = 'apple-darwin' ] && command -v xattr >/dev/null 2>&1; then
    xattr -d com.apple.quarantine "$new" 2>/dev/null || true
fi
mv -f "$new" "$dest/navo" || fail "не удалось поставить navo в $dest"

if ! "$dest/navo" --version >/dev/null 2>&1; then
    fail "$dest/navo не запускается на этой системе"
fi

# ~/.local/bin reads better than the expanded home folder
show=$dest
case $dest in "$HOME"/*) show="\$HOME${dest#"$HOME"}" ;; esac

printf '\n'
say "Готово: navo $tag в $show/navo."
case ":$PATH:" in
    *":$dest:"*)
        say 'Запустите navo в новом окне терминала.'
        ;;
    *)
        say "Папки $show нет в PATH. Добавьте строку"
        say ''
        say "    export PATH=\"$show:\$PATH\""
        say ''
        if [ "$os" = 'apple-darwin' ]; then
            say 'в ~/.zprofile (zsh, оболочка macOS по умолчанию) или в ~/.bash_profile (bash),'
        else
            say 'в ~/.profile или ~/.bashrc (bash), либо в ~/.zprofile (zsh),'
        fi
        say 'откройте новое окно терминала и запустите navo.'
        ;;
esac
printf '\n'
