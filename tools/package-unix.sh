#!/bin/sh
# Package a release build of navo for Linux or macOS.
#
#   tools/package-unix.sh <target> <version> [binary]
#
# Makes dist/navo-<version>-<target>.tar.gz holding the folder
# navo-<version>-<target>/ with navo, LICENSE and README.md. The binary is
# target/<target>/release/navo when it exists, else target/release/navo.
# Used by .github/workflows/release.yml for both Linux and macOS.
set -eu
# bsdtar on macOS would otherwise add ._* AppleDouble entries for extended attributes
export COPYFILE_DISABLE=1

target=${1:?usage: package-unix.sh <target> <version> [binary]}
version=${2:?usage: package-unix.sh <target> <version> [binary]}
version=${version#v}
bin=${3:-}
if [ -z "$bin" ]; then
    if [ -x "target/$target/release/navo" ]; then
        bin="target/$target/release/navo"
    else
        bin="target/release/navo"
    fi
fi
[ -x "$bin" ] || { echo "package-unix.sh: no binary at $bin" >&2; exit 1; }

name="navo-$version-$target"
rm -rf "dist/$name"
mkdir -p "dist/$name"
cp "$bin" LICENSE README.md "dist/$name/"
chmod 755 "dist/$name/navo"
tar -C dist -czf "dist/$name.tar.gz" "$name"
rm -rf "dist/$name"
echo "dist/$name.tar.gz"
