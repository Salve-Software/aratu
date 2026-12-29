#!/bin/sh
# Tests the `browser` example on the booted iOS simulator, from inside its process: the web view among the
# elements of the app, and then a page apart, which is private and stays within its site.
#   sh crates/aratu-web/test.sh
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
phone="${ARATU_SIMULATOR:-booted}"
out="$root/target/aarch64-apple-ios-sim/page"
mkdir -p "$out"

cd "$root"
app="$(cargo aratu build ios --package browser)"
# Without it, UIKit gives no frame to an accessibility element, and the test touches by them.
xcrun simctl spawn "$phone" defaults write com.apple.Accessibility \
    ApplicationAccessibilityEnabled -bool true
xcrun simctl install "$phone" "$app"
for test in page apart; do
    xcrun -sdk iphonesimulator clang -dynamiclib -fobjc-arc -O1 -Wall -Wextra \
        -target arm64-apple-ios17.0-simulator -framework UIKit -framework CoreGraphics \
        -framework WebKit "$here/tests/$test.m" -o "$out/$test.dylib"
    SIMCTL_CHILD_DYLD_INSERT_LIBRARIES="$out/$test.dylib" xcrun simctl launch --console \
        --terminate-running-process "$phone" dev.aratu.browser | tee "$out/output.txt"
    grep -q '^ok$' "$out/output.txt"
done
