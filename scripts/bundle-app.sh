#!/usr/bin/env bash
# A minimal unsigned-for-distribution Cicerone.app, so macOS (and computer use) treats the dev build as an app; M6 replaces it.
# Finder and `open` give an app launchd's minimal PATH, so this shell's PATH and the repo's core are baked into LSEnvironment.
set -euo pipefail
cd "$(dirname "$0")/../app"
xml() { sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' <<<"$1"; }
env_keys="  <key>PATH</key><string>$(xml "$PATH")</string>"
cli="$(cd .. && pwd)/core/dist/cli.js"
if [[ -x "$cli" ]]; then
  env_keys+=$'\n'"  <key>CICERONE_BIN</key><string>$(xml "$cli")</string>"
fi
target="${CARGO_TARGET_DIR:-$HOME/.cargo-target/cicerone}"
CARGO_TARGET_DIR="$target" cargo build --release
out="$target/release/Cicerone.app"
rm -rf "$out"
mkdir -p "$out/Contents/MacOS" "$out/Contents/Resources"
cp "$target/release/cicerone-app" "$out/Contents/MacOS/cicerone-app"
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
  <key>LSEnvironment</key>
  <dict>
$env_keys
  </dict>
</dict>
</plist>
PLIST
codesign --force --sign - "$out"
echo "LSEnvironment baked into Info.plist:" >&2
echo "  PATH=$PATH" >&2
if [[ -x "$cli" ]]; then
  echo "  CICERONE_BIN=$cli" >&2
else
  echo "  CICERONE_BIN unset ($cli is not built and linked), so cicerone is looked up on that PATH" >&2
fi
echo "$out"
