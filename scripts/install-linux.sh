#!/bin/bash
# Builds and installs for this user, so the desktop can find it: program, launcher and icons.
# scripts/install-linux.sh --remove takes all of it away again.
set -euo pipefail

cd "$(dirname "$0")/.."
cargo="${CARGO:-$HOME/.cargo/bin/cargo}"
# The desktop matches windows to the launcher and icon by this name.
id=org.escapefromny.Terminal
data="${XDG_DATA_HOME:-$HOME/.local/share}"
program="$data/$id/terminal"
launcher="$data/applications/$id.desktop"
sizes="16 32 48 64 128 256 512"

refresh() {
    # Optional: desktops notice by themselves sooner or later.
    update-desktop-database "$data/applications" 2>/dev/null || true
    gtk-update-icon-cache --quiet --ignore-theme-index "$data/icons/hicolor" 2>/dev/null || true
}

if [[ "${1:-}" == --remove ]]; then
    rm -f "$program" "$launcher"
    rmdir "$data/$id" 2>/dev/null || true
    for size in $sizes; do
        rm -f "$data/icons/hicolor/${size}x$size/apps/$id.png"
    done
    refresh
    exit
fi

"$cargo" build --release
mkdir -p "$data/$id" "$data/applications"
# Swapped in by rename, since a running program can't be overwritten.
cp target/release/terminal "$program.new"
mv -f "$program.new" "$program"
for size in $sizes; do
    install -Dm644 "assets/icon/linux-$size.png" "$data/icons/hicolor/${size}x$size/apps/$id.png"
done
cat > "$launcher" <<EOF
[Desktop Entry]
Type=Application
Name=Terminal
Comment=A terminal with a block for each command
Exec="$program"
Icon=$id
Terminal=false
Categories=System;TerminalEmulator;
Keywords=shell;prompt;command;zsh;
StartupWMClass=$id
EOF
refresh
echo "$launcher"
