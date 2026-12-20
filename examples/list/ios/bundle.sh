#!/bin/sh
set -eu
target="${1:-aarch64-apple-ios-sim}"
root="$(cd "$(dirname "$0")/../../.." && pwd)"
app="$root/target/$target/release/List.app"
cargo build --release -p list --target "$target" --manifest-path "$root/Cargo.toml"
rm -rf "$app"
mkdir -p "$app"
cp "$root/target/$target/release/list" "$app/list"
cp "$root/examples/list/ios/Info.plist" "$app/Info.plist"
echo "$app"
