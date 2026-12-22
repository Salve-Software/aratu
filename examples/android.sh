#!/bin/sh
# Builds an APK around an example's shared library, Aratu's activity and the Java of whatever else
# it depends on, which is in the `java` folder of each crate:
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

java="$(cargo tree -p "$package" -e normal --target "$target" --prefix none --format '{p}' \
    --manifest-path "$root/Cargo.toml" | sed -n 's/.*(\(\/.*\)).*/\1/p' | sort -u | \
    while read -r crate; do [ ! -d "$crate/java" ] || echo "$crate/java"; done)"
built="${CARGO_TARGET_DIR:-$root/target}/$target/$profile"
out="$built/$package-apk"
mkdir -p "$out"
sed -e "s/@PACKAGE@/$package/g" -e "s/@NAME@/$name/g" "$manifest" > "$out/AndroidManifest.xml"
sh "$root/examples/apk.sh" "$out/$name.apk" "$out/AndroidManifest.xml" \
    "$built/lib$library.so" $java
