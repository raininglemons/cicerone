#!/usr/bin/env bash
# A minimal unsigned-for-distribution Cicerone.app with the core bundled inside it; M6 replaces it.
set -euo pipefail
cd "$(dirname "$0")/../app"
target="${CARGO_TARGET_DIR:-$HOME/.cargo-target/cicerone}"
CARGO_TARGET_DIR="$target" cargo build --release
out="$target/release/Cicerone.app"
rm -rf "$out"
mkdir -p "$out/Contents/MacOS" "$out/Contents/Resources"
cp "$target/release/cicerone-app" "$out/Contents/MacOS/cicerone-app"
(cd .. && yarn run -T esbuild core/src/cli.ts --bundle --platform=node --format=esm --target=node22 \
  --log-level=warning --outfile="$out/Contents/Resources/cicerone.mjs")
chmod +x "$out/Contents/Resources/cicerone.mjs"
iconset="$(mktemp -d)/Cicerone.iconset"
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" assets/icon.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
  sips -z $((size * 2)) $((size * 2)) assets/icon.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$out/Contents/Resources/Cicerone.icns"
cat >"$out/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>dev.cicerone.app</string>
  <key>CFBundleName</key><string>Cicerone</string>
  <key>CFBundleExecutable</key><string>cicerone-app</string>
  <key>CFBundleIconFile</key><string>Cicerone</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.0.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
</dict>
</plist>
PLIST
codesign --force --sign - "$out"
echo "$out"
