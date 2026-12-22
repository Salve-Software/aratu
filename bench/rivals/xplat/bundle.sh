#!/bin/sh
# Builds the Aratu arm of xplat-benchmarks with the profile apps ship with, and prints the package:
#   XPLAT_BENCHMARKS=<clone> sh bench/rivals/xplat/bundle.sh ios|android
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../.." && pwd)"
case "$1" in
ios)
    target="${IOS_TARGET:-aarch64-apple-ios-sim}"
    cargo build --profile ship -p xplat-bench --bin xplat-bench --target "$target" \
        --manifest-path "$root/Cargo.toml"
    built="${CARGO_TARGET_DIR:-$root/target}/$target/ship"
    app="$built/XplatBench.app"
    rm -rf "$app"
    mkdir -p "$app"
    cp "$built/xplat-bench" "$app/xplat-bench"
    cp "$here/Info.plist" "$app/Info.plist"
    echo "$app"
    ;;
android)
    sh "$root/examples/android.sh" xplat-bench XplatBench "$here/AndroidManifest.xml"
    ;;
*)
    echo "usage: bundle.sh ios|android" >&2
    exit 1
    ;;
esac
