#!/bin/sh
# Runs the crate's tests on the booted iOS simulator, where Metal and Core Text are not those of
# macOS, and uses the `mail` example as VoiceOver does, checking what it is told:
#   sh crates/aratu-metal/test.sh
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
out="$root/target/aarch64-apple-ios-sim/reader"
mkdir -p "$out"

CARGO_TARGET_AARCH64_APPLE_IOS_SIM_RUNNER="xcrun simctl spawn booted" \
    cargo test --release -p aratu-metal --target aarch64-apple-ios-sim \
    --manifest-path "$root/Cargo.toml" --lib --test net --test quads --test text

app="$(sh "$root/examples/mail/ios/bundle.sh" | tail -1)"
xcrun -sdk iphonesimulator clang -dynamiclib -fobjc-arc -O1 -Wall -Wextra \
    -target arm64-apple-ios17.0-simulator -framework UIKit -framework CoreGraphics \
    "$here/tests/reader/reader.m" -o "$out/reader.dylib"
xcrun simctl install booted "$app"
SIMCTL_CHILD_DYLD_INSERT_LIBRARIES="$out/reader.dylib" xcrun simctl launch --console \
    --terminate-running-process booted dev.aratu.mail | tee "$out/said.txt"
grep -q '^ok$' "$out/said.txt"
