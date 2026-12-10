#!/bin/sh
# Makes the Google Play feature graphic (1024x500, JPEG, no transparency):
#   docs/store/feature-graphic.jpg  (and feature-graphic.png for previews)
# Run from the app folder after `cargo build`. Needs Google Chrome (headless).
set -e
cd "$(dirname "$0")/.."
D=tools/feature_graphic
./target/debug/sawasdee --open light:lesson --screenshot "$D/shot-lesson.png"
./target/debug/sawasdee --open light:learn-demo --screenshot "$D/shot-learn.png"
CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
TMP=$(mktemp -d)
"$CHROME" --headless --disable-gpu --hide-scrollbars --allow-file-access-from-files \
  --user-data-dir="$TMP" --window-size=1024,500 --force-device-scale-factor=1 \
  --screenshot="$PWD/docs/store/feature-graphic.png" "file://$PWD/$D/index.html" >/dev/null 2>&1
rm -rf "$TMP"
sips -s format jpeg -s formatOptions 92 docs/store/feature-graphic.png --out docs/store/feature-graphic.jpg >/dev/null
sips -g pixelWidth -g pixelHeight -g hasAlpha docs/store/feature-graphic.jpg | tail -3
