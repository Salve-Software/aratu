#!/bin/sh
# Builds an APK around the example's shared library, with the SDK's own tools and no Gradle.
set -eu
root="$(cd "$(dirname "$0")/../../.." && pwd)"
sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
bin="$(ls -d "$sdk"/ndk/*/toolchains/llvm/prebuilt/*/bin | sort | tail -1)"
tools="$(ls -d "$sdk"/build-tools/* | sort | tail -1)"
platform="$(ls -d "$sdk"/platforms/android-* | sort | tail -1)"
target=aarch64-linux-android

export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$bin/aarch64-linux-android30-clang"
export CC_aarch64_linux_android="$bin/aarch64-linux-android30-clang"
export AR_aarch64_linux_android="$bin/llvm-ar"
cargo rustc --release -p rects --lib --crate-type cdylib --target "$target" \
    --manifest-path "$root/Cargo.toml"

out="$root/target/$target/release/rects-apk"
rm -rf "$out"
mkdir -p "$out/lib/arm64-v8a"
cp "$root/target/$target/release/librects.so" "$out/lib/arm64-v8a/"
"$tools/aapt2" link -o "$out/unaligned.apk" -I "$platform/android.jar" \
    --manifest "$root/examples/rects/android/AndroidManifest.xml"
(cd "$out" && zip -q -0 unaligned.apk lib/arm64-v8a/librects.so)
"$tools/zipalign" -f -P 16 4 "$out/unaligned.apk" "$out/Rects.apk"
"$tools/apksigner" sign --ks "${KEYSTORE:-$HOME/.android/debug.keystore}" \
    --ks-pass "pass:${KEYSTORE_PASSWORD:-android}" "$out/Rects.apk"
echo "$out/Rects.apk"
