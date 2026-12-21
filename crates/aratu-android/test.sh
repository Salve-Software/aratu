#!/bin/sh
# Uses the `mail` example as a screen reader does, on a device or an emulator, and checks what it
# is told:
#   sh crates/aratu-android/test.sh
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
adb="${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb"
out="$root/target/aarch64-linux-android/reader"
mkdir -p "$out"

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
