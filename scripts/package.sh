#!/usr/bin/env bash
#
# Package a built terminal binary for one target.
#
#   scripts/package.sh <binary> <version> <target> [dist-dir]
#
# Writes <dist-dir>/efny-terminal-<version>-<target>.tar.gz and a .sha256 beside
# it. Linux archives also include the desktop entry and hicolor icons under
# share/. dist-dir defaults to ./dist.

set -euo pipefail

NAME=efny-terminal
APP_ID=org.escapefromny.Terminal
ROOT=$(cd "$(dirname "$0")/.." && pwd)

usage() {
    echo "usage: $0 <binary> <version> <target> [dist-dir]" >&2
    exit 2
}

fail() {
    echo "error: $*" >&2
    exit 1
}

[ $# -ge 3 ] && [ $# -le 4 ] || usage

binary=$1
version=$2
target=$3
dist=${4:-dist}

[ -f "$binary" ] || fail "binary not found: $binary"
[ -x "$binary" ] || fail "binary is not executable: $binary"

case $version in
    v*) fail "version must not start with 'v': $version" ;;
    "" | *[!0-9A-Za-z.+-]*) fail "invalid version: '$version'" ;;
esac
case $target in
    "" | *[!0-9A-Za-z._-]*) fail "invalid target: '$target'" ;;
esac

mkdir -p "$dist"
dist=$(cd "$dist" && pwd)
archive="$NAME-$version-$target.tar.gz"

stage=$(mktemp -d "$dist/.stage.XXXXXX")
trap 'rm -rf "$stage"' EXIT

cp "$binary" "$stage/$NAME"
chmod 755 "$stage/$NAME"
cp "$ROOT/LICENSE" "$stage/LICENSE"

entries=("$NAME" "LICENSE")

case $target in
    *-linux-*)
        mkdir -p "$stage/share/applications"
        for size in 16 32 48 64 128 256 512; do
            mkdir -p "$stage/share/icons/hicolor/${size}x${size}/apps"
            cp "$ROOT/assets/icon/linux-$size.png" \
                "$stage/share/icons/hicolor/${size}x${size}/apps/$APP_ID.png"
        done
        cat > "$stage/share/applications/$APP_ID.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=EFNY Terminal
Comment=A terminal with a block for each command
Exec=$NAME
Icon=$APP_ID
Terminal=false
Categories=System;TerminalEmulator;
Keywords=shell;prompt;command;zsh;
StartupWMClass=$APP_ID
EOF
        entries+=("share")
        ;;
esac

# COPYFILE_DISABLE keeps macOS tar from adding AppleDouble (._*) entries.
(cd "$stage" && COPYFILE_DISABLE=1 tar -czf "$dist/$archive" "${entries[@]}")
if command -v shasum >/dev/null; then
    sha256() { shasum -a 256 "$@"; }
else
    sha256() { sha256sum "$@"; }
fi
(cd "$dist" && sha256 "$archive" > "$archive.sha256")

echo "$dist/$archive"
