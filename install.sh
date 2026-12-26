#!/usr/bin/env bash
#
# Build and install Terminal locally for development.
#
#   ./install.sh            # debug build (default)
#   ./install.sh --release  # release build
#   ./install.sh --remove   # uninstall
#
# macOS: installs /Applications/Terminal.app and links ~/.local/bin/efny-terminal.
# Linux: installs ~/.local/bin/efny-terminal, the desktop entry, and hicolor icons.

set -euo pipefail

cd "$(dirname "$0")"

CARGO="${CARGO:-$HOME/.cargo/bin/cargo}"
NAME=efny-terminal
APP_ID=org.escapefromny.Terminal
APP_NAME="Terminal.app"
SIZES="16 32 48 64 128 256 512"

profile=debug
cargo_flags=()
remove=0

usage() {
    cat <<EOF >&2
usage: $0 [--release | --remove | -h | --help]

  (default)   build debug binary and install for local development
  --release   build optimized release binary and install
  --remove    remove the installed app, binary, launcher, and icons
EOF
    exit "${1:-2}"
}

while [ $# -gt 0 ]; do
    case $1 in
        --release)
            profile=release
            cargo_flags=(--release)
            ;;
        --remove)
            remove=1
            ;;
        -h | --help)
            usage 0
            ;;
        *)
            echo "error: unknown option: $1" >&2
            usage 2
            ;;
    esac
    shift
done

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
bin_dir="${XDG_BIN_HOME:-$HOME/.local/bin}"

install_macos() {
    local app="/Applications/$APP_NAME"
    local link="$bin_dir/$NAME"

    if [ "$remove" = 1 ]; then
        rm -rf "$app"
        if [ -L "$link" ] && [ "$(readlink "$link")" = "$app/Contents/MacOS/$NAME" ]; then
            rm -f "$link"
        fi
        echo "Removed $app"
        return
    fi

    "$CARGO" build "${cargo_flags[@]}"
    local built="target/$profile/terminal"

    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    # Swap by rename: macOS kills a running app whose binary is overwritten in place.
    cp "$built" "$app/Contents/MacOS/$NAME.new"
    chmod 755 "$app/Contents/MacOS/$NAME.new"
    mv -f "$app/Contents/MacOS/$NAME.new" "$app/Contents/MacOS/$NAME"

    local iconset="target/bundle/Terminal.iconset"
    rm -rf "$iconset"
    mkdir -p "$iconset"
    for size in 16 32 128 256 512; do
        cp "assets/icon/mac-$size.png" "$iconset/icon_${size}x$size.png"
        cp "assets/icon/mac-$((size * 2)).png" "$iconset/icon_${size}x$size@2x.png"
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
    <key>CFBundleName</key><string>Terminal</string>
    <key>CFBundleDisplayName</key><string>Terminal</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF

    codesign --force --sign - "$app"

    mkdir -p "$bin_dir"
    ln -sf "$app/Contents/MacOS/$NAME" "$link"

    echo "Installed $app ($profile) and linked $link"
}

refresh_linux_desktop() {
    local data=$1
    update-desktop-database "$data/applications" 2>/dev/null || true
    gtk-update-icon-cache --quiet --ignore-theme-index "$data/icons/hicolor" 2>/dev/null || true
}

install_linux() {
    local data="${XDG_DATA_HOME:-$HOME/.local/share}"
    local program="$bin_dir/$NAME"
    local launcher="$data/applications/$APP_ID.desktop"

    if [ "$remove" = 1 ]; then
        rm -f "$program" "$launcher"
        for size in $SIZES; do
            rm -f "$data/icons/hicolor/${size}x${size}/apps/$APP_ID.png"
        done
        refresh_linux_desktop "$data"
        echo "Removed $program and $launcher"
        return
    fi

    "$CARGO" build "${cargo_flags[@]}"
    local built="target/$profile/terminal"

    mkdir -p "$bin_dir" "$data/applications"
    # Swap by rename, since a running program can't be overwritten.
    cp "$built" "$program.new"
    chmod 755 "$program.new"
    mv -f "$program.new" "$program"

    for size in $SIZES; do
        install -Dm644 "assets/icon/linux-$size.png" \
            "$data/icons/hicolor/${size}x${size}/apps/$APP_ID.png"
    done

    cat > "$launcher" <<EOF
[Desktop Entry]
Type=Application
Name=Terminal
Comment=A terminal with a block for each command
Exec="$program"
Icon=$APP_ID
Terminal=false
Categories=System;TerminalEmulator;
Keywords=shell;prompt;command;zsh;
StartupWMClass=$APP_ID
EOF

    refresh_linux_desktop "$data"
    echo "Installed $program ($profile) and $launcher"
}

case "$(uname -s)" in
    Darwin) install_macos ;;
    Linux)  install_linux ;;
    *)      echo "error: unsupported OS: $(uname -s)" >&2; exit 1 ;;
esac
