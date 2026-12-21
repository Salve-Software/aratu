#!/bin/sh
# Builds an APK around an example's shared library and Aratu's activity, with the SDK's own tools
# and no Gradle:
#   sh examples/android.sh <package> <Name>
# PROFILE=release builds it faster, for a library about twice as large.
set -eu
package="$1"
name="$2"
root="$(cd "$(dirname "$0")/.." && pwd)"
sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
bin="$(ls -d "$sdk"/ndk/*/toolchains/llvm/prebuilt/*/bin | sort | tail -1)"
tools="$(ls -d "$sdk"/build-tools/* | sort | tail -1)"
platform="$(ls -d "$sdk"/platforms/android-* | sort | tail -1)"
target=aarch64-linux-android
profile="${PROFILE:-ship}"

export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$bin/aarch64-linux-android30-clang"
export CC_aarch64_linux_android="$bin/aarch64-linux-android30-clang"
export AR_aarch64_linux_android="$bin/llvm-ar"
cargo rustc --profile "$profile" -p "$package" --lib --crate-type cdylib --target "$target" \
    --manifest-path "$root/Cargo.toml"

out="$root/target/$target/$profile/$package-apk"
rm -rf "$out"
mkdir -p "$out/lib/arm64-v8a"
sed -e "s/@PACKAGE@/$package/g" -e "s/@NAME@/$name/g" "$root/examples/AndroidManifest.xml" \
    > "$out/AndroidManifest.xml"
cp "$root/target/$target/$profile/lib$package.so" "$out/lib/arm64-v8a/"
mkdir -p "$out/classes"
javac -nowarn -source 11 -target 11 -classpath "$platform/android.jar" -d "$out/classes" \
    "$root/crates/aratu-android/java/dev/aratu/AratuActivity.java" 2>&1 |
    grep -v 'system modules path not set\|^1 warning$' || true
"$tools/d8" --release --min-api 30 --lib "$platform/android.jar" --output "$out" \
    $(find "$out/classes" -name '*.class')
"$tools/aapt2" link -o "$out/unaligned.apk" -I "$platform/android.jar" \
    --manifest "$out/AndroidManifest.xml"
(cd "$out" && zip -q -0 unaligned.apk "lib/arm64-v8a/lib$package.so" && zip -q unaligned.apk classes.dex)
"$tools/zipalign" -f -P 16 4 "$out/unaligned.apk" "$out/$name.apk"
"$tools/apksigner" sign --ks "${KEYSTORE:-$HOME/.android/debug.keystore}" \
    --ks-pass "pass:${KEYSTORE_PASSWORD:-android}" "$out/$name.apk"
echo "$out/$name.apk"
