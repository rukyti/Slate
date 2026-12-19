#!/usr/bin/env bash
# Regenerate every Slate icon from the SVGs in packaging/icon/.
# Requires: rsvg-convert, ImageMagick, node_modules (@tauri-apps/cli).
set -euo pipefail
cd "$(dirname "$0")/.."

ICON_DIR=src-tauri/icons
SRC=packaging/icon
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

IM=convert
command -v magick >/dev/null 2>&1 && IM=magick

rsvg-convert -w 1024 -h 1024 "$SRC/slate.svg" -o "$TMP/icon-1024.png"

npx tauri icon "$TMP/icon-1024.png" -o "$ICON_DIR"
# Only the Windows and Linux icons are used.
rm -rf "$ICON_DIR/android" "$ICON_DIR/ios"
rm -f "$ICON_DIR"/Square*Logo.png "$ICON_DIR/StoreLogo.png" "$ICON_DIR/icon.icns"

# Hand-tuned small sizes: replace the downscaled master where it turns to mush.
for s in 16 24 32 48; do
  rsvg-convert -w "$s" -h "$s" "$SRC/slate-small.svg" -o "$TMP/small-$s.png"
done
cp "$TMP/small-32.png" "$ICON_DIR/32x32.png"
for s in 64 128 256; do
  rsvg-convert -w "$s" -h "$s" "$SRC/slate.svg" -o "$TMP/big-$s.png"
done
# ICO frames: 16/24/32/48 from the small variant, 64/128/256 from the master.
"$IM" "$TMP/small-16.png" "$TMP/small-24.png" "$TMP/small-32.png" "$TMP/small-48.png" \
      "$TMP/big-64.png" "$TMP/big-128.png" "$TMP/big-256.png" "$ICON_DIR/icon.ico"

# Tray: full-colour simplified glyph, 64x64 (2x of the 32px grid; the OS scales down).
rsvg-convert -w 64 -h 64 "$SRC/slate-small.svg" -o "$ICON_DIR/tray.png"

echo "Icons written to $ICON_DIR"
