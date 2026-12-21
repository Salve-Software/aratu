#!/bin/sh
# Builds the native Android arm with the SDK's own tools and prints the APK:
#   sh bench/android/bundle.sh
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
tools="$(ls -d "$sdk"/build-tools/* | sort | tail -1)"
platform="$(ls -d "$sdk"/platforms/android-* | sort | tail -1)"
out="$here/../build/android"
rm -rf "$out"
mkdir -p "$out/classes"
javac -nowarn -source 11 -target 11 -encoding UTF-8 -classpath "$platform/android.jar" \
    -d "$out/classes" $(find "$here/views-mail" -name '*.java') 2>&1 |
    grep -v 'system modules path not set\|warning\|^Note:' || true
"$tools/d8" --release --min-api 30 --lib "$platform/android.jar" --output "$out" \
    $(find "$out/classes" -name '*.class')
"$tools/aapt2" link -o "$out/unaligned.apk" -I "$platform/android.jar" \
    --manifest "$here/AndroidManifest.xml"
(cd "$out" && zip -q unaligned.apk classes.dex)
"$tools/zipalign" -f 4 "$out/unaligned.apk" "$out/views-mail.apk"
"$tools/apksigner" sign --ks "${KEYSTORE:-$HOME/.android/debug.keystore}" \
    --ks-pass "pass:${KEYSTORE_PASSWORD:-android}" "$out/views-mail.apk"
echo "$(cd "$out" && pwd)/views-mail.apk"
