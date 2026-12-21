#!/bin/sh
set -eu
target="${1:-aarch64-apple-ios-sim}"
root="$(cd "$(dirname "$0")/../../.." && pwd)"
app="$root/target/$target/release/Cards.app"
cargo build --release -p cards --target "$target" --manifest-path "$root/Cargo.toml"
rm -rf "$app"
mkdir -p "$app"
cp "$root/target/$target/release/cards" "$app/cards"
cp "$root/examples/cards/ios/Info.plist" "$app/Info.plist"
echo "$app"
