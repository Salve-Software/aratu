#!/bin/sh
# Opens the `browser` example on the booted iOS simulator and looks at it from inside: where the page
# is, who gets the touches on it, and what is drawn over it:
#   sh crates/aratu-web/test.sh
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
out="$root/target/aarch64-apple-ios-sim/page"
mkdir -p "$out"

app="$(sh "$root/examples/browser/ios/bundle.sh" | tail -1)"
xcrun -sdk iphonesimulator clang -dynamiclib -fobjc-arc -O1 -Wall -Wextra \
    -target arm64-apple-ios17.0-simulator -framework UIKit -framework CoreGraphics \
    -framework WebKit "$here/tests/page.m" -o "$out/page.dylib"
xcrun simctl install booted "$app"
SIMCTL_CHILD_DYLD_INSERT_LIBRARIES="$out/page.dylib" xcrun simctl launch --console \
    --terminate-running-process booted dev.aratu.browser | tee "$out/said.txt"
grep -q '^ok$' "$out/said.txt"
