#!/bin/bash
# Builds target/bundle/Terminal.app from a release build.
set -euo pipefail

cd "$(dirname "$0")/.."
cargo="${CARGO:-$HOME/.cargo/bin/cargo}"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=target/bundle/Terminal.app

"$cargo" build --release
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
# Swapped in by rename: macOS kills a running app whose binary is overwritten in place.
cp target/release/terminal "$app/Contents/MacOS/terminal.new"
mv -f "$app/Contents/MacOS/terminal.new" "$app/Contents/MacOS/terminal"

iconset=target/bundle/Terminal.iconset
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
    <key>CFBundleExecutable</key><string>terminal</string>
    <key>CFBundleIdentifier</key><string>org.escapefromny.Terminal</string>
    <key>CFBundleIconFile</key><string>Terminal</string>
    <key>CFBundleName</key><string>Terminal</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
codesign --force --sign - "$app"
echo "$app"
