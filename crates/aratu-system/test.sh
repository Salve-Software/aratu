#!/bin/sh
# Tests the `services` example on the booted iOS simulator, from inside its process.
#   sh crates/aratu-system/test.sh
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
phone="${ARATU_SIMULATOR:-booted}"
out="$root/target/aarch64-apple-ios-sim/services-test"
mkdir -p "$out"

cd "$root"
app="$(cargo aratu build ios --package services)"
xcrun -sdk iphonesimulator clang -dynamiclib -fobjc-arc -O1 -Wall -Wextra \
    -target arm64-apple-ios17.0-simulator -framework UIKit -framework CoreGraphics \
    -framework ImageIO -framework UserNotifications "$here/tests/services.m" -o "$out/services.dylib"
xcrun simctl uninstall "$phone" dev.aratu.services
xcrun simctl install "$phone" "$app"
export SIMCTL_CHILD_DYLD_INSERT_LIBRARIES="$out/services.dylib"
for launch in first next; do
    [ "$launch" = first ] || export SIMCTL_CHILD_NEXT_LAUNCH=1
    xcrun simctl launch --console --terminate-running-process "$phone" dev.aratu.services \
        | tee "$out/output.txt"
    grep -q '^ok$' "$out/output.txt"
done
