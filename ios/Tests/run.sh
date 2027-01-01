#!/bin/sh
# The checks that need no iPhone: the shared readers' own tests, then the
# app's model code run against those readers on this Mac.
set -eu

cd "$(dirname "$0")/.."
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

cargo test --locked --manifest-path native/Cargo.toml
cargo build --locked --release --manifest-path native/Cargo.toml

swiftc RoomLeft/Capacity.swift Tests/CapacityTests.swift -o "$work/CapacityTests"
"$work/CapacityTests"

swiftc -swift-version 5 -parse-as-library \
  RoomLeft/Capacity.swift RoomLeft/Readings.swift RoomLeft/Plans.swift RoomLeft/Overview.swift \
  RoomLeft/Glance.swift RoomLeft/Samples.swift RoomLeft/UsageClient.swift RoomLeft/Core.swift \
  Tests/ReadingsTests.swift \
  -import-objc-header RoomLeft/RoomLeftCore.h -L native/target/release -lroomleft_ios \
  -o "$work/ReadingsTests"
"$work/ReadingsTests"
