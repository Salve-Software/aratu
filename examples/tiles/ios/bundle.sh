#!/bin/sh
set -eu
target="${1:-aarch64-apple-ios-sim}"
root="$(cd "$(dirname "$0")/../../.." && pwd)"
app="$root/target/$target/release/Tiles.app"
cargo build --release -p tiles --target "$target" --manifest-path "$root/Cargo.toml"
rm -rf "$app"
mkdir -p "$app"
cp "$root/target/$target/release/tiles" "$app/tiles"
cp "$root/examples/tiles/ios/Info.plist" "$app/Info.plist"
echo "$app"
