#!/bin/sh
# Runs the tests that need Android, on a device or an emulator: those of what the shell has only
# there, the conformance tests of the HTTP sender, and those that drive an example: `mail`, `notes`,
# `browser`, `components`, `chat` and `services` as a screen reader does, and `form` and `views` with
# fingers and keys. Some of these run a second time in the activity of another app.
#   sh crates/aratu-android/test.sh
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
adb="$sdk/platform-tools/adb"
target=aarch64-linux-android
bin="$(ls -d "$sdk"/ndk/*/toolchains/llvm/prebuilt/*/bin | sort | tail -1)"
out="$root/target/$target/app-tests"
mkdir -p "$out"

export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$bin/$target"30-clang
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUNNER="sh $root/scripts/run_on_android.sh"
cargo test --manifest-path "$root/Cargo.toml" --target "$target" -p aratu-android -p aratu-shell --lib

cargo build --release -p aratu-android --example in_app --target "$target" \
    --manifest-path "$root/Cargo.toml"
in_app="$(sh "$root/scripts/apk.sh" "$out/InApp.apk" "$here/examples/in_app/AndroidManifest.xml" \
    "$here/java" "$root/target/$target/release/examples/libin_app.so")"
"$adb" install -r "$in_app" >/dev/null
"$adb" logcat -c
"$adb" shell am start -W -n dev.aratu.inapp/dev.aratu.AratuActivity >/dev/null
output=""
for _ in $(seq 60); do
    output="$("$adb" logcat -d -v raw -s RustStdoutStderr)"
    if echo "$output" | grep -qE '^ok$|panicked'; then
        break
    fi
    sleep 1
done
echo "$output"
"$adb" shell am force-stop dev.aratu.inapp
echo "$output" | grep -q '^ok$'

cd "$root"
tests="$(sh "$root/scripts/apk.sh" "$out/Tests.apk" "$here/tests/apps/AndroidManifest.xml" \
    "$here/tests/apps")"
"$adb" install -r "$tests" >/dev/null
drive() {
    app="$1"
    shift
    apk="$(cargo aratu build android --package "$app")"
    # An app that is replaced while in the foreground restarts, which would disturb the test.
    "$adb" shell am force-stop "dev.aratu.$app"
    "$adb" install -r "$apk" >/dev/null
    for test in "$@"; do
        "$adb" shell am instrument -w "dev.aratu.tests/.$test" | tee "$out/$test.txt"
        grep -q '^ok$' "$out/$test.txt"
    done
}
drive mail AccessibilityTest
drive notes ActionsTest
drive browser PageTest
drive components AppearanceTest
drive chat KeyboardTest
drive services LinksTest DeviceTest MediaTest
drive form TextMenuTest KeysTest LifeTest
drive views TouchTest MenuTest

# The same apps on the main thread, in an activity that is not of Aratu.
host() {
    app="$1"
    shift
    cargo aratu build android --package "$app" >/dev/null
    "$bin/llvm-strip" -o "$out/libhosted.so" "target/$target/release/lib$app.so"
    apk="$(sh scripts/apk.sh "$out/Hosted.apk" "$here/tests/host/AndroidManifest.xml" \
        "$out/libhosted.so" "$here/java" "$here/tests/host" crates/aratu-system/java \
        crates/aratu-web/java)"
    "$adb" shell am force-stop dev.aratu.hosted
    "$adb" install -r "$apk" >/dev/null
    for test in "$@"; do
        "$adb" shell am instrument -w -e host true "dev.aratu.tests/.$test" |
            tee "$out/hosted-$test.txt"
        grep -q '^ok$' "$out/hosted-$test.txt"
    done
}
host mail BackKeyTest AccessibilityTest
host form HostTest KeysTest LifeTest
host notes AnswerTest
host views TouchTest MenuTest
host components AppearanceTest
