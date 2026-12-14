#!/usr/bin/env bash
# Renders docs/plan/mockups/*.html to PNGs next to them with headless Chrome.
# Sizes come from a "size: WxH" comment on the first line of each file.
set -euo pipefail
cd "$(dirname "$0")/../docs/plan/mockups"
chrome="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
for f in [!_]*.html; do
    size=$(head -1 "$f" | sed -n 's/.*size: \([0-9]*x[0-9]*\).*/\1/p')
    size=${size:-900x560}
    "$chrome" --headless=new --hide-scrollbars --force-device-scale-factor=2 \
        --window-size="${size/x/,}" --screenshot="$PWD/${f%.html}.png" "file://$PWD/$f" 2>/dev/null
done
echo "mockups rendered"
