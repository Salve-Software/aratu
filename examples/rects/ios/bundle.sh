#!/bin/sh
set -eu
target="${1:-aarch64-apple-ios-sim}"
root="$(cd "$(dirname "$0")/../../.." && pwd)"
app="$root/target/$target/release/Rects.app"
cargo build --release -p rects --target "$target" --manifest-path "$root/Cargo.toml"
rm -rf "$app"
mkdir -p "$app"
cp "$root/target/$target/release/rects" "$app/rects"
cp "$root/examples/rects/ios/Info.plist" "$app/Info.plist"
echo "$app"
