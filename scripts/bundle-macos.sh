#!/usr/bin/env bash
# Wraps a built fidget binary in Fidget.app and zips it.
# Usage: scripts/bundle-macos.sh <binary> <version> <out.zip>
set -euo pipefail
bin="$1" version="$2" out="$3"
work="$(mktemp -d)"
app="$work/Fidget.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/fidget"
# Icon compiled from assets/AppIcon.icon by scripts/build-icon.sh.
here="$(cd "$(dirname "$0")/.." && pwd)"
cp "$here/assets/macos/Assets.car" "$here/assets/macos/AppIcon.icns" "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Fidget</string>
  <key>CFBundleDisplayName</key><string>Fidget</string>
  <key>CFBundleIdentifier</key><string>com.antoinenz.fidget</string>
  <key>CFBundleExecutable</key><string>fidget</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundleIconName</key><string>AppIcon</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>CFBundleVersion</key><string>${version}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSUIElement</key><true/>
  <key>NSHumanReadableCopyright</key><string>Copyright 2026 Antoine Rossi. MIT licence.</string>
</dict>
</plist>
PLIST
codesign --force --deep -s - "$app"
ditto -c -k --norsrc --noextattr --noqtn --keepParent "$app" "$out"
rm -rf "$work"
