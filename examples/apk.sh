#!/bin/sh
# Packs an APK with the SDK's own tools and no Gradle, and prints where it is:
#   sh examples/apk.sh <out.apk> <AndroidManifest.xml> <Java file or folder> [<library.so>]
set -eu
out="$1"
manifest="$2"
java="$3"
library="${4:-}"
sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
tools="$(ls -d "$sdk"/build-tools/* | sort | tail -1)"
android="$(ls -d "$sdk"/platforms/android-* | sort | tail -1)/android.jar"
work="${out%.apk}-parts"

rm -rf "$work"
mkdir -p "$work/classes" "$work/lib/arm64-v8a"
if ! javac -nowarn -source 11 -target 11 -encoding UTF-8 -classpath "$android" \
    -d "$work/classes" $(find "$java" -name '*.java') >"$work/javac.log" 2>&1; then
    cat "$work/javac.log" >&2
    exit 1
fi
"$tools/d8" --release --min-api 30 --lib "$android" --output "$work" \
    $(find "$work/classes" -name '*.class')
"$tools/aapt2" link -o "$work/unaligned.apk" -I "$android" --manifest "$manifest"
if [ -n "$library" ]; then
    cp "$library" "$work/lib/arm64-v8a/"
    (cd "$work" && zip -q -0 unaligned.apk "lib/arm64-v8a/$(basename "$library")")
fi
(cd "$work" && zip -q unaligned.apk classes.dex)
"$tools/zipalign" -f -P 16 4 "$work/unaligned.apk" "$out"
"$tools/apksigner" sign --ks "${KEYSTORE:-$HOME/.android/debug.keystore}" \
    --ks-pass "pass:${KEYSTORE_PASSWORD:-android}" "$out"
echo "$out"
