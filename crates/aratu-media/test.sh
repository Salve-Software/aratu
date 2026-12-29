#!/bin/sh
# Tests the sound and the film of the `services` example on an iOS simulator, from inside its process:
# on the booted one, or on that of ARATU_SIMULATOR.
#   sh crates/aratu-media/test.sh
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
phone="${ARATU_SIMULATOR:-booted}"
out="$root/target/aarch64-apple-ios-sim/media-test"
mkdir -p "$out"

cd "$root"
app="$(cargo aratu build ios --package services)"
xcrun -sdk iphonesimulator clang -dynamiclib -fobjc-arc -O1 -Wall -Wextra \
    -target arm64-apple-ios17.0-simulator -framework UIKit -framework CoreGraphics \
    -framework AVFoundation -framework CoreMedia -framework MediaPlayer "$here/tests/media.m" \
    -o "$out/media.dylib"
xcrun simctl uninstall "$phone" dev.aratu.services
xcrun simctl install "$phone" "$app"
SIMCTL_CHILD_DYLD_INSERT_LIBRARIES="$out/media.dylib" xcrun simctl launch --console \
    --terminate-running-process "$phone" dev.aratu.services | tee "$out/output.txt"
grep -q '^ok$' "$out/output.txt"
