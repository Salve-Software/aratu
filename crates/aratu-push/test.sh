#!/bin/sh
# Sends the `push` example messages as its server would, and wakes it as the system does: on the booted iOS
# simulator, looking from inside its process, or on an Android emulator, where it is open, away and ended.
#   sh crates/aratu-push/test.sh ios
#   sh crates/aratu-push/test.sh android
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
out="$root/target/push-test"
mkdir -p "$out"
cd "$root"

on_iphone() {
    phone="${ARATU_SIMULATOR:-booted}"
    app="$(cargo aratu build ios --package push)"
    xcrun -sdk iphonesimulator clang -dynamiclib -fobjc-arc -O1 -Wall -Wextra \
        -target arm64-apple-ios17.0-simulator -framework UIKit -framework CoreGraphics \
        -framework UserNotifications "$here/tests/push.m" -o "$out/push.dylib"
    xcrun simctl uninstall "$phone" dev.aratu.push
    xcrun simctl install "$phone" "$app"
    export SIMCTL_CHILD_DYLD_INSERT_LIBRARIES="$out/push.dylib"
    launch
    export SIMCTL_CHILD_NEXT_LAUNCH=1
    for how in "push --data tide=high" refresh; do
        xcrun simctl terminate "$phone" dev.aratu.push
        # shellcheck disable=SC2086
        cargo aratu $how --package push --device "${ARATU_SIMULATOR:-ios}"
        sleep 2
        launch
    done
}
launch() {
    xcrun simctl launch --console --terminate-running-process "$phone" dev.aratu.push |
        while read -r line; do
            echo "$line"
            # shellcheck disable=SC2086
            case "$line" in "send "*) send ${line#send } ;; esac
        done | tee "$out/ios.txt"
    grep -q '^ok$' "$out/ios.txt"
}
send() {
    case "$1" in
        --*) ;;
        *) set -- "$1" --body in --link "aratu-push://boats/$1" ;;
    esac
    cargo aratu push "$@" --package push --device "${ARATU_SIMULATOR:-ios}"
}

# The shell of a phone acts in the name of an app only if that is one for development.
on_android() {
    adb="${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb"
    tests="$(sh scripts/apk.sh "$out/Tests.apk" crates/aratu-android/tests/apps/AndroidManifest.xml \
        crates/aratu-android/tests/apps)"
    "$adb" install -r "$tests" >/dev/null
    "$adb" uninstall dev.aratu.push >/dev/null || true
    cargo aratu run --once --package push android &
    log=$!
    trap 'kill "$log" 2>/dev/null || true' EXIT
    until "$adb" shell pidof dev.aratu.push >/dev/null; do
        sleep 1
    done
    "$adb" shell am instrument -w dev.aratu.tests/.PushTest | tee "$out/android.txt"
    grep -q '^ok$' "$out/android.txt"
}

case "${1:-}" in
    ios) on_iphone ;;
    android) on_android ;;
    *) echo "ios or android?" >&2 && exit 2 ;;
esac
