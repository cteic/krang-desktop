#!/bin/sh
# Builds Krang Desktop.app from the release binary. iced has no bundler, and
# macOS needs a bundle for the Dock, the app switcher and a sharp window on
# a Retina screen.
#
#   scripts/bundle-macos.sh [output-dir]     # default: target/release
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
out=${1:-"$here/target/release"}
app="$out/Krang Desktop.app"

cargo build --release --manifest-path "$here/Cargo.toml"

rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "$here/target/release/krang-desktop" "$app/Contents/MacOS/krang-desktop"
# App Nap would slow the timer and the agents' replies while the window is
# hidden, so the bundle asks macOS not to apply it.
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Krang Desktop</string>
  <key>CFBundleDisplayName</key><string>Krang Desktop</string>
  <key>CFBundleIdentifier</key><string>ie.cteic.krang-shell</string>
  <key>CFBundleExecutable</key><string>krang-desktop</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>0.1.0</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSAppNapIsDisabled</key><true/>
</dict>
</plist>
PLIST
# Signed for this Mac only, with no identity. macOS lets only a signed
# bundle ask to send notifications.
codesign --force --sign - "$app"
echo "$app"
