#!/bin/bash
# Convert the existing Tide artwork to standard and Retina Finder sizes.
set -euo pipefail
cd "$(dirname "$0")/../app/src-tauri/icons"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/icon.iconset"
# Leave a transparent inset so the full-bleed Windows tile matches its neighbors.
sips -z 824 824 -p 1024 1024 icon.png --out "$work/tile.png" >/dev/null
for size in 16 32 128 256 512; do
    base="$work/icon.iconset/icon_${size}x${size}"
    sips -Z "$size" "$work/tile.png" --out "$base.png" >/dev/null
    sips -Z "$((size * 2))" "$work/tile.png" --out "$base@2x.png" >/dev/null
done
iconutil -c icns "$work/icon.iconset" -o icon.icns
