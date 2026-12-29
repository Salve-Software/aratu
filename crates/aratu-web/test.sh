#!/bin/sh
# Tests the `browser` example on the booted iOS simulator, from inside its process.
#   sh crates/aratu-web/test.sh
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
phone="${ARATU_SIMULATOR:-booted}"
out="$root/target/aarch64-apple-ios-sim/page"
mkdir -p "$out"

cd "$root"
app="$(cargo aratu build ios --package browser)"
xcrun -sdk iphonesimulator clang -dynamiclib -fobjc-arc -O1 -Wall -Wextra \
    -target arm64-apple-ios17.0-simulator -framework UIKit -framework CoreGraphics \
    -framework WebKit "$here/tests/page.m" -o "$out/page.dylib"
# Without it, UIKit gives no frame to an accessibility element, and the test touches by them.
xcrun simctl spawn "$phone" defaults write com.apple.Accessibility \
    ApplicationAccessibilityEnabled -bool true
xcrun simctl install "$phone" "$app"
SIMCTL_CHILD_DYLD_INSERT_LIBRARIES="$out/page.dylib" xcrun simctl launch --console \
    --terminate-running-process "$phone" dev.aratu.browser | tee "$out/output.txt"
grep -q '^ok$' "$out/output.txt"
