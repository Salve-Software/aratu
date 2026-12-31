#!/bin/sh
# Packs the APK of a test or of a native app of a benchmark, and prints its path. The apps made
# with Aratu are packed by `cargo aratu build android`.
#   sh scripts/apk.sh <out.apk> <AndroidManifest.xml> (<library.so> | <library.aar> | <Java file or folder>)...
# A folder of Java may have the resources of the app in `res`.
set -eu
out="$1"
manifest="$2"
shift 2
work="${out%.apk}-parts"
rm -rf "$work"
mkdir -p "$work/classes" "$work/lib/arm64-v8a"

java=""
resources=""
libraries=""
jars=""
for part in "$@"; do
    case "$part" in
        *.so) libraries="$libraries $part" ;;
        *.aar)
            unzip -q "$part" -d "$work/aar"
            libraries="$libraries $(ls "$work"/aar/jni/arm64-v8a/*.so)"
            jars="$work/aar/classes.jar"
            ;;
        *)
            java="$java $part"
            [ ! -d "$part/res" ] || resources="$part/res"
            ;;
    esac
done
sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
tools="$(ls -d "$sdk"/build-tools/* | grep -v rc | sort -V | tail -n 1)"
android="$(ls -d "$sdk"/platforms/android-* | grep -v beta | sort -V | tail -n 1)/android.jar"

if ! javac -nowarn -source 11 -target 11 -encoding UTF-8 -classpath "$android${jars:+:$jars}" \
    -d "$work/classes" $(find $java -name '*.java') >"$work/javac.log" 2>&1; then
    cat "$work/javac.log" >&2
    exit 1
fi
"$tools/d8" --release --min-api 30 --lib "$android" --output "$work" \
    $jars $(find "$work/classes" -name '*.class')
if [ -n "$resources" ]; then
    "$tools/aapt2" compile --dir "$resources" -o "$work/resources.zip"
    resources="$work/resources.zip"
fi
"$tools/aapt2" link -o "$work/unaligned.apk" -I "$android" --manifest "$manifest" $resources
for library in $libraries; do
    cp "$library" "$work/lib/arm64-v8a/"
    (cd "$work" && zip -q -0 unaligned.apk "lib/arm64-v8a/$(basename "$library")")
done
(cd "$work" && zip -q unaligned.apk classes.dex)
"$tools/zipalign" -f -P 16 4 "$work/unaligned.apk" "$out"
"$tools/apksigner" sign --ks "${KEYSTORE:-$HOME/.android/debug.keystore}" \
    --ks-pass "pass:${KEYSTORE_PASSWORD:-android}" "$out"
echo "$out"
