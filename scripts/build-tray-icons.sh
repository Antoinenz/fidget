#!/usr/bin/env bash
# Renders assets/tray/*.svg to the PNGs the app embeds: black (macOS template
# images, light Windows taskbars) and white (dark taskbars, Linux panels).
# Needs macOS (sips). Run after changing a tray SVG and commit the results.
set -euo pipefail
cd "$(dirname "$0")/../assets/tray"
for svg in *.svg; do
    state=${svg%.svg}
    sips -s format png -Z 44 "$state.svg" --out "$state-black.png" >/dev/null
    sed 's/#000/#fff/g' "$state.svg" > "/tmp/fidget-$state-white.svg"
    sips -s format png -Z 44 "/tmp/fidget-$state-white.svg" --out "$state-white.png" >/dev/null
    rm "/tmp/fidget-$state-white.svg"
done
echo "tray icons rendered"
