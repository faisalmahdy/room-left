#!/bin/sh
# Builds the readers shared with the other Room Left apps as the static library
# the iPhone and iPad app links. Xcode runs this before it compiles Swift:
#
#   native/build.sh <folder for libroomleft_ios.a>
#
# It reads PLATFORM_NAME and ARCHS as Xcode sets them. Outside Xcode it builds
# for a real device. Rust and its iOS targets must be installed (../README.md).
set -eu

out="${1:?usage: build.sh <folder for libroomleft_ios.a>}"
here="$(cd "$(dirname "$0")" && pwd)"

case "${PLATFORM_NAME:-iphoneos}" in
  iphoneos) targets="aarch64-apple-ios" ;;
  iphonesimulator)
    targets=""
    for arch in ${ARCHS:-arm64}; do
      case "$arch" in
        arm64) targets="$targets aarch64-apple-ios-sim" ;;
        x86_64) targets="$targets x86_64-apple-ios" ;;
        *) echo "error: Room Left has no readers for $arch" >&2; exit 1 ;;
      esac
    done ;;
  *) echo "error: Room Left has no readers for ${PLATFORM_NAME}" >&2; exit 1 ;;
esac

# Xcode started from the Dock gives scripts no login PATH, so the usual homes
# of Cargo are searched as well: rustup's own folder, and Homebrew's rustup,
# which keeps its tools outside Homebrew's shared bin.
known="${CARGO_HOME:-$HOME/.cargo}/bin:/opt/homebrew/opt/rustup/bin:/usr/local/opt/rustup/bin:/opt/homebrew/bin:/usr/local/bin"
cargo="$(PATH="$known:$PATH" command -v cargo || true)"
if [ -z "$cargo" ]; then
  echo "error: Rust is needed to build Room Left's readers. Install it from https://rustup.rs and run: rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios" >&2
  exit 1
fi

# Xcode's settings for the iPhone SDK would be applied to the helper programs
# Cargo builds for this Mac, and its compilers come first on PATH. So Cargo
# gets a small environment of its own, with the system's compiler.
path="$(dirname "$cargo"):$known:/usr/bin:/bin:/usr/sbin:/sbin"

tool() {
  env -i HOME="$HOME" PATH="$path" \
    ${CARGO_HOME:+CARGO_HOME="$CARGO_HOME"} ${RUSTUP_HOME:+RUSTUP_HOME="$RUSTUP_HOME"} \
    ${RUSTUP_TOOLCHAIN:+RUSTUP_TOOLCHAIN="$RUSTUP_TOOLCHAIN"} ${DEVELOPER_DIR:+DEVELOPER_DIR="$DEVELOPER_DIR"} \
    IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-16.0}" "$@"
}

parts="$out/parts"
rm -rf "$parts"
mkdir -p "$parts"
count=0
for target in $targets; do
  if ! tool cargo build --locked --release --manifest-path "$here/Cargo.toml" --target "$target"; then
    echo "error: Could not build Room Left's readers for $target. If the target is missing, run: rustup target add $target" >&2
    exit 1
  fi
  cp "$here/target/$target/release/libroomleft_ios.a" "$parts/$target.a"
  count=$((count + 1))
done

if [ "$count" -eq 1 ]; then
  mv "$parts"/*.a "$out/libroomleft_ios.a"
else
  tool lipo -create "$parts"/*.a -output "$out/libroomleft_ios.a"
fi
rm -rf "$parts"
