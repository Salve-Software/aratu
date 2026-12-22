#!/bin/sh
# Runs on a device or an emulator what only an app can check: what is asked of whoever sends
# requests, and what a screen reader is told of the `mail` example, used as one uses it:
#   sh crates/aratu-android/test.sh
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
adb="$sdk/platform-tools/adb"
target=aarch64-linux-android
bin="$(ls -d "$sdk"/ndk/*/toolchains/llvm/prebuilt/*/bin | sort | tail -1)"
out="$root/target/$target/reader"
mkdir -p "$out"

export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$bin/$target"30-clang
cargo build --release -p aratu-android --example net --target "$target" \
    --manifest-path "$root/Cargo.toml"
net="$(sh "$root/examples/apk.sh" "$out/Net.apk" "$here/examples/net/AndroidManifest.xml" \
    "$here/java" "$root/target/$target/release/examples/libnet.so")"
"$adb" install -r "$net" >/dev/null
"$adb" logcat -c
"$adb" shell am start -W -n dev.aratu.net/dev.aratu.AratuActivity >/dev/null
heard=""
for _ in $(seq 60); do
    heard="$("$adb" logcat -d -v raw -s RustStdoutStderr)"
    if echo "$heard" | grep -qE '^ok$|panicked'; then
        break
    fi
    sleep 1
done
echo "$heard"
"$adb" shell am force-stop dev.aratu.net
echo "$heard" | grep -q '^ok$'

app="$(sh "$root/examples/mail/android/bundle.sh" | tail -1)"
reader="$(sh "$root/examples/apk.sh" "$out/Reader.apk" "$here/tests/reader/AndroidManifest.xml" \
    "$here/tests/reader")"
# An app in front when it is replaced starts again by itself, and then again for the reader.
"$adb" shell am force-stop dev.aratu.mail
for apk in "$app" "$reader"; do
    "$adb" install -r "$apk" >/dev/null
done
"$adb" shell am instrument -w dev.aratu.reader/.Reader | tee "$out/said.txt"
grep -q '^ok$' "$out/said.txt"
