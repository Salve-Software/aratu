#!/bin/sh
# Runs the tests that need Android, on a device or an emulator: those of what the shell has only
# there, the conformance tests of the HTTP sender, and those that drive an example: `mail`, `notes`,
# `browser`, `components`, `samples`, `chat` and `services` as a screen reader does, and `form` and
# `views` with fingers and keys. The widget of `shopping` is on a home screen that is the test. Some of
# these run again as the library of another app, in an activity of that one.
#   sh crates/aratu-android/test.sh
#   ONLY="RestTest PageTest" sh crates/aratu-android/test.sh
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

run_inside() {
    cargo test --manifest-path "$root/Cargo.toml" --target "$target" -p aratu-android -p aratu-shell --lib

    cargo build --release -p aratu-android --example in_app --target "$target" \
        --manifest-path "$root/Cargo.toml"
    in_app="$(sh "$root/scripts/apk.sh" "$out/InApp.apk" "$here/examples/in_app/AndroidManifest.xml" \
        "$here/java" "$root/target/$target/release/examples/libin_app.so")"
    "$adb" install -r "$in_app" >/dev/null
    "$adb" logcat -c
    # Before Android 13 an app has no folder for temporary files unless it is told one.
    "$adb" shell am start -W -n dev.aratu.inapp/dev.aratu.AratuActivity \
        --esa aratu.environment TMPDIR=/data/data/dev.aratu.inapp/cache >/dev/null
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
}
if [ -z "${ONLY:-}" ]; then
    run_inside
fi

cd "$root"
tests="$(sh "$root/scripts/apk.sh" "$out/Tests.apk" "$here/tests/apps/AndroidManifest.xml" \
    "$here/tests/apps")"
"$adb" install -r "$tests" >/dev/null
# Of the tests with these names, those that are asked for.
asked_for() {
    for test in "$@"; do
        case " ${ONLY:-$test} " in *" $test "*) echo "$test" ;; esac
    done
}
drive() {
    app="$1"
    shift
    asked="$(asked_for "$@")"
    [ -n "$asked" ] || return 0
    apk="$(cargo aratu build android --package "$app")"
    # An app that is replaced while in the foreground restarts, which would disturb the test.
    "$adb" shell am force-stop "dev.aratu.$app"
    "$adb" install -r "$apk" >/dev/null
    for test in $asked; do
        "$adb" shell am instrument -w "dev.aratu.tests/.$test" | tee "$out/$test.txt"
        grep -q '^ok$' "$out/$test.txt"
    done
}
drive mail AccessibilityTest RestTest
drive notes ActionsTest StylesTest
drive browser PageTest PageApartTest
drive components AppearanceTest RolesTest PasswordsTest
drive samples BarIconsTest
drive chat KeyboardTest
drive services LinksTest DeviceTest MediaTest FilesTest OwnerTest PeopleTest PicturesTest PlaceTest \
    TransfersTest
# A code before the camera: the emulator hangs it on a wall of its scene, and walks there. A phone has none.
if [ -n "$(asked_for CodesTest)" ] &&
    "$adb" emu virtualscene-image wall "$here/tests/fixtures/code.png" 2>/dev/null | grep -q '^OK'; then
    "$adb" emu automation play "$sdk/emulator/resources/macros/Walk_to_image_room" >/dev/null
    sleep 25
    drive services CodesTest
fi
drive form TextMenuTest KeysTest LifeTest
drive samples LottieTest
drive samples BoardTest
drive views TouchTest MenuTest FieldTest
drive shopping WidgetTest

# The same apps in an activity that is not of Aratu, on the main thread or on one of their own.
host() {
    on_main_thread="$1"
    app="$2"
    shift 2
    asked="$(asked_for "$@")"
    [ -n "$asked" ] || return 0
    library="$(cargo aratu build android --library --package "$app")"
    manifest="$out/HostManifest.xml"
    sed -e "s/{library}/$app/" -e "s/{on_main_thread}/$on_main_thread/" \
        "$here/tests/host/AndroidManifest.xml" >"$manifest"
    apk="$(sh scripts/apk.sh "$out/Hosted.apk" "$manifest" "$library" "$here/tests/host")"
    "$adb" shell am force-stop dev.aratu.hosted
    "$adb" install -r "$apk" >/dev/null
    for test in $asked; do
        "$adb" shell am instrument -w -e host true "dev.aratu.tests/.$test" |
            tee "$out/hosted-$test.txt"
        grep -q '^ok$' "$out/hosted-$test.txt"
    done
}
host true form HostTest
for on_main_thread in true false; do
    host "$on_main_thread" mail BackKeyTest AccessibilityTest
    host "$on_main_thread" form KeysTest LifeTest
    host "$on_main_thread" notes AnswerTest TogetherTest
    host "$on_main_thread" views TouchTest MenuTest FieldTest
    host "$on_main_thread" components AppearanceTest
done
