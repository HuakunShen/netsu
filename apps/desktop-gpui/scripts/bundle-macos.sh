#!/usr/bin/env bash
# Builds target/release/netsu.app: the release binary, the app icon and an Info.plist.
# The Dock and the app menu read the icon and name from the bundle, not from the bare
# executable, so run the .app (open target/release/netsu.app) to see the real icon.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release
version=$(sed -n 's/^version = "\(.*\)"/\1/p' ../../netsu-rs/Cargo.toml | head -1)
app=target/release/netsu.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/netsu-gpui "$app/Contents/MacOS/netsu-gpui"
cp assets/netsu.icns "$app/Contents/Resources/netsu.icns"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>netsu-gpui</string>
  <key>CFBundleIdentifier</key><string>tech.huakun.netsu</string>
  <key>CFBundleName</key><string>netsu</string>
  <key>CFBundleDisplayName</key><string>netsu</string>
  <key>CFBundleIconFile</key><string>netsu</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

# Ad-hoc signature so macOS accepts the bundle locally. Developer ID signing and
# notarisation belong to the release workflow.
codesign --force --deep --sign - "$app"
echo "built $app ($version)"
