#!/bin/bash
# Builds target/bundle/TerminalDev.app from a release build.
set -euo pipefail

cd "$(dirname "$0")/.."
cargo="${CARGO:-$HOME/.cargo/bin/cargo}"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=target/bundle/TerminalDev.app

"$cargo" build --release
mkdir -p "$app/Contents/MacOS"
# Swapped in by rename: macOS kills a running app whose binary is overwritten in place.
cp target/release/terminal "$app/Contents/MacOS/terminal.new"
mv -f "$app/Contents/MacOS/terminal.new" "$app/Contents/MacOS/terminal"
cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key><string>terminal</string>
    <key>CFBundleIdentifier</key><string>com.bsneed.terminal</string>
    <key>CFBundleName</key><string>TerminalDev</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
codesign --force --sign - "$app"
echo "$app"
