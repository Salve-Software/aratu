#!/bin/sh
set -eu
target="${1:-aarch64-apple-ios-sim}"
root="$(cd "$(dirname "$0")/../../.." && pwd)"
app="$root/target/$target/release/Photo.app"
cargo build --release -p photo --target "$target" --manifest-path "$root/Cargo.toml"
rm -rf "$app"
mkdir -p "$app"
cp "$root/target/$target/release/photo" "$app/photo"
cp "$root/examples/photo/ios/Info.plist" "$app/Info.plist"
echo "$app"
