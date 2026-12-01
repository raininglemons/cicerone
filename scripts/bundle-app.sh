#!/usr/bin/env bash
# A minimal unsigned-for-distribution Cicerone.app, so macOS (and computer use) treats the dev build as an app; M6 replaces it.
set -euo pipefail
cd "$(dirname "$0")/../app"
target="${CARGO_TARGET_DIR:-$HOME/.cargo-target/cicerone}"
CARGO_TARGET_DIR="$target" cargo build --release
out="$target/release/Cicerone.app"
rm -rf "$out"
mkdir -p "$out/Contents/MacOS"
cp "$target/release/cicerone-app" "$out/Contents/MacOS/cicerone-app"
cat >"$out/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>dev.cicerone.app</string>
  <key>CFBundleName</key><string>Cicerone</string>
  <key>CFBundleExecutable</key><string>cicerone-app</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.0.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
</dict>
</plist>
PLIST
codesign --force --sign - "$out"
echo "$out"
