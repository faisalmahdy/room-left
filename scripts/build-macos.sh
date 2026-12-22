#!/bin/bash
# ./scripts/build-macos.sh             Build and ad hoc sign a native .app
# ./scripts/build-macos.sh bundle      Also create a drag-to-Applications DMG
# ./scripts/build-macos.sh universal   Build a DMG for both Apple silicon and Intel
#   Requires rustup target add aarch64-apple-darwin x86_64-apple-darwin
# ./scripts/build-macos.sh package     Package an existing native release with custom-protocol
set -euo pipefail
cd "$(dirname "$0")/.."

task=${1:-build}
case "$task" in
    build|bundle|universal|package) ;;
    *) echo "Usage: $0 [build|bundle|universal|package]" >&2; exit 2 ;;
esac
if [[ $(uname -s) != Darwin ]]; then
    echo "Building Room Left for macOS requires a Mac with the Xcode Command Line Tools." >&2
    exit 1
fi

src=app/src-tauri
name=$(plutil -extract productName raw "$src/tauri.conf.json")
id=$(plutil -extract identifier raw "$src/tauri.conf.json")
minimum=$(plutil -extract bundle.macOS.minimumSystemVersion raw "$src/tauri.macos.conf.json")
version=$(awk -F'"' '/^version = "/ {print $2; exit}' Cargo.toml)
: "${version:?Missing workspace version}"
export MACOSX_DEPLOYMENT_TARGET="$minimum"
target=${CARGO_TARGET_DIR:-target}
bundle="$target/release/bundle"
mkdir -p "$bundle/macos"
stage=$(mktemp -d "$bundle/macos/.stage.XXXXXX")
trap 'rm -rf "$stage"' EXIT
app="$stage/$name.app"
mkdir -p "$app/Contents/"{MacOS,Resources}
exe="$app/Contents/MacOS/roomleft"

# Rust panic locations survive stripping. Avoid embedding personal checkout
# paths, keeping any compiler flags the caller set.
if [[ -z ${CARGO_ENCODED_RUSTFLAGS:-} && -z ${RUSTFLAGS:-} ]]; then
    export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/builder"$'\x1f'"--remap-path-prefix=$PWD=/room-left"
fi

# Build the embedded frontend directly. No development server or Tauri CLI needed.
build() {
    cargo build --locked -p roomleft --release --features custom-protocol "$@"
}

if [[ "$task" == universal ]]; then
    build --target aarch64-apple-darwin
    build --target x86_64-apple-darwin
    lipo -create "$target/"{aarch64,x86_64}"-apple-darwin/release/roomleft" -output "$exe"
    lipo "$exe" -verify_arch arm64 x86_64
    arch=universal
else
    if [[ "$task" != package ]]; then build; fi
    install -m 755 "$target/release/roomleft" "$exe"
    arch=$(lipo -archs "$exe")
fi

# Keep the same menu-bar-only plist additions as Tauri's bundler.
plist="$app/Contents/Info.plist"
cp "$src/Info.plist" "$plist"
plutil -insert CFBundleInfoDictionaryVersion -string 6.0 "$plist"
plutil -insert CFBundlePackageType -string APPL "$plist"
plutil -insert CFBundleName -string "$name" "$plist"
plutil -insert CFBundleDisplayName -string "$name" "$plist"
plutil -insert CFBundleIdentifier -string "$id" "$plist"
plutil -insert CFBundleExecutable -string roomleft "$plist"
plutil -insert CFBundleIconFile -string icon.icns "$plist"
plutil -insert CFBundleShortVersionString -string "$version" "$plist"
plutil -insert CFBundleVersion -string "$version" "$plist"
plutil -insert LSMinimumSystemVersion -string "$minimum" "$plist"
plutil -insert LSApplicationCategoryType -string public.app-category.utilities "$plist"
plutil -insert NSHighResolutionCapable -bool YES "$plist"
plutil -lint -s "$plist"
cp "$src/icons/icon.icns" LICENSE NOTICE.md "$app/Contents/Resources/"
codesign --force --sign - "$app"
codesign --verify --strict --deep "$app"

if [[ "$task" != build ]]; then
    chmod 755 "$stage"
    ln -s /Applications "$stage/Applications"
    mkdir -p "$bundle/dmg"
    dmg="RoomLeft_${version}_${arch}.dmg"
    hdiutil create -quiet -ov -volname "$name" -srcfolder "$stage" -fs HFS+ -format UDZO "$bundle/dmg/$dmg"
    hdiutil verify -quiet "$bundle/dmg/$dmg"
    (cd "$bundle/dmg" && shasum -a 256 "$dmg" > "$dmg.sha256")
    echo "Built $bundle/dmg/$dmg"
fi
if [[ -e "$bundle/macos/$name.app" ]]; then
    mv "$bundle/macos/$name.app" "$stage/previous.app"
fi
mv "$app" "$bundle/macos/"
echo "Built $bundle/macos/$name.app"
