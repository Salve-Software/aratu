#!/bin/sh
# Builds an APK around an example's shared library and Aratu's activity:
#   sh examples/android.sh <package> <Name> [<AndroidManifest.xml>]
# PROFILE=release builds it faster, for a library about twice as large.
set -eu
package="$1"
name="$2"
root="$(cd "$(dirname "$0")/.." && pwd)"
manifest="${3:-$root/examples/AndroidManifest.xml}"
library="$(echo "$package" | tr - _)"
sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
bin="$(ls -d "$sdk"/ndk/*/toolchains/llvm/prebuilt/*/bin | sort | tail -1)"
target=aarch64-linux-android
profile="${PROFILE:-ship}"

export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$bin/aarch64-linux-android30-clang"
export CC_aarch64_linux_android="$bin/aarch64-linux-android30-clang"
export AR_aarch64_linux_android="$bin/llvm-ar"
cargo rustc --profile "$profile" -p "$package" --lib --crate-type cdylib --target "$target" \
    --manifest-path "$root/Cargo.toml" -- \
    -C link-arg=-Wl,--pack-dyn-relocs=relr -C link-arg=-Wl,--icf=all \
    -C link-arg=-Wl,-z,max-page-size=16384

built="${CARGO_TARGET_DIR:-$root/target}/$target/$profile"
out="$built/$package-apk"
mkdir -p "$out"
sed -e "s/@PACKAGE@/$package/g" -e "s/@NAME@/$name/g" "$manifest" > "$out/AndroidManifest.xml"
sh "$root/examples/apk.sh" "$out/$name.apk" "$out/AndroidManifest.xml" \
    "$root/crates/aratu-android/java" "$built/lib$library.so"
