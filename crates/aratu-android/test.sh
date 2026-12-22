#!/bin/sh
# Runs the tests that need an app, on a device or an emulator: the conformance tests of the HTTP
# sender, and the accessibility test, which drives the `mail` example.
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
cargo build --release -p aratu-android --example net --target "$target" \
    --manifest-path "$root/Cargo.toml"
net="$(sh "$root/examples/apk.sh" "$out/Net.apk" "$here/examples/net/AndroidManifest.xml" \
    "$here/java" "$root/target/$target/release/examples/libnet.so")"
"$adb" install -r "$net" >/dev/null
"$adb" logcat -c
"$adb" shell am start -W -n dev.aratu.net/dev.aratu.AratuActivity >/dev/null
output=""
for _ in $(seq 60); do
    output="$("$adb" logcat -d -v raw -s RustStdoutStderr)"
    if echo "$output" | grep -qE '^ok$|panicked'; then
        break
    fi
    sleep 1
done
echo "$output"
"$adb" shell am force-stop dev.aratu.net
echo "$output" | grep -q '^ok$'

mail="$(sh "$root/examples/mail/android/bundle.sh" | tail -1)"
test="$(sh "$root/examples/apk.sh" "$out/Accessibility.apk" \
    "$here/tests/accessibility/AndroidManifest.xml" "$here/tests/accessibility")"
# An app that is replaced while in the foreground restarts, which would disturb the test.
"$adb" shell am force-stop dev.aratu.mail
for apk in "$mail" "$test"; do
    "$adb" install -r "$apk" >/dev/null
done
"$adb" shell am instrument -w dev.aratu.accessibility/.AccessibilityTest | tee "$out/output.txt"
grep -q '^ok$' "$out/output.txt"
