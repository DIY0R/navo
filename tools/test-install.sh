#!/bin/sh
# Run install.sh against the tarballs built in this CI job, served from a local
# HTTP server, and check that the installed navo answers --version.
#
#   tools/test-install.sh <version> [dist dir]
#
# Writes a temporary SHA256SUMS.txt into the dist dir (the publish job makes the
# real one) and removes it afterwards, so the uploaded artifact holds only the
# packages.
set -eu

version=${1:?usage: test-install.sh <version> [dist dir]}
version=${version#v}
dist=${2:-dist}
# a free port, so that a parallel job or a developer's server does not clash
port=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')

cd "$dist"
if command -v shasum >/dev/null 2>&1; then
    shasum -a 256 ./*.tar.gz >SHA256SUMS.txt
else
    sha256sum ./*.tar.gz >SHA256SUMS.txt
fi
sed -i.bak 's# \./# #; s# \*\./# *#' SHA256SUMS.txt && rm -f SHA256SUMS.txt.bak
cat SHA256SUMS.txt
cd - >/dev/null

python3 -m http.server "$port" --bind 127.0.0.1 --directory "$dist" >/dev/null 2>&1 &
server=$!
bindir=$(mktemp -d "${TMPDIR:-/tmp}/navo-test-install.XXXXXX")
cleanup() {
    kill "$server" 2>/dev/null || true
    rm -rf "$bindir" "$dist/SHA256SUMS.txt"
}
trap cleanup EXIT INT TERM

i=0
until curl -fs "http://127.0.0.1:$port/SHA256SUMS.txt" >/dev/null 2>&1; do
    i=$((i + 1))
    [ "$i" -lt 50 ] || { echo "test-install.sh: the local server did not start" >&2; exit 1; }
    sleep 0.2
done

NAVO_VERSION="$version" NAVO_BASE_URL="http://127.0.0.1:$port" NAVO_INSTALL_DIR="$bindir" sh install.sh

out=$("$bindir/navo" --version)
echo "installed: $out"
case $out in
    *"$version"*) ;;
    *) echo "test-install.sh: expected version $version in '$out'" >&2; exit 1 ;;
esac
if [ "$(uname -s)" = Darwin ]; then
    codesign -v --verbose=2 "$bindir/navo"
    if xattr -p com.apple.quarantine "$bindir/navo" >/dev/null 2>&1; then
        echo "test-install.sh: the installed navo is still quarantined" >&2
        exit 1
    fi
fi
echo "test-install.sh: ok"
