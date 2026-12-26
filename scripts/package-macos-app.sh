#!/usr/bin/env bash
#
# Package a built macOS binary as an EFNY Terminal.app bundle archive for the
# Homebrew cask.
#
#   scripts/package-macos-app.sh <binary> <version> <target> [dist-dir]
#
# Writes <dist-dir>/efny-terminal-<version>-<target>.app.tar.gz and its .sha256.
# Must run on macOS (uses iconutil and codesign).

set -euo pipefail

NAME=efny-terminal
APP_NAME="EFNY Terminal.app"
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
    *-apple-darwin) ;;
    *) fail "expected a macOS target triple, got: '$target'" ;;
esac

mkdir -p "$dist"
dist=$(cd "$dist" && pwd)
archive="$NAME-$version-$target.app.tar.gz"

stage=$(mktemp -d "$dist/.app-stage.XXXXXX")
trap 'rm -rf "$stage"' EXIT

app="$stage/$APP_NAME"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/$NAME"
chmod 755 "$app/Contents/MacOS/$NAME"

iconset="$stage/Terminal.iconset"
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
    cp "$ROOT/assets/icon/mac-$size.png" "$iconset/icon_${size}x$size.png"
    cp "$ROOT/assets/icon/mac-$((size * 2)).png" "$iconset/icon_${size}x$size@2x.png"
done
iconutil --convert icns --output "$app/Contents/Resources/Terminal.icns" "$iconset"

cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key><string>$NAME</string>
    <key>CFBundleIdentifier</key><string>$APP_ID</string>
    <key>CFBundleIconFile</key><string>Terminal</string>
    <key>CFBundleName</key><string>EFNY Terminal</string>
    <key>CFBundleDisplayName</key><string>EFNY Terminal</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF

codesign --force --sign - "$app"

(cd "$stage" && COPYFILE_DISABLE=1 tar -czf "$dist/$archive" "$APP_NAME")
(cd "$dist" && shasum -a 256 "$archive" > "$archive.sha256")

echo "$dist/$archive"
