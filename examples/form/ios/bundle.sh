#!/bin/sh
set -eu
target="${1:-aarch64-apple-ios-sim}"
root="$(cd "$(dirname "$0")/../../.." && pwd)"
app="$root/target/$target/release/Form.app"
cargo build --release -p form --target "$target" --manifest-path "$root/Cargo.toml"
rm -rf "$app"
mkdir -p "$app"
cp "$root/target/$target/release/form" "$app/form"
cp "$root/examples/form/ios/Info.plist" "$app/Info.plist"
echo "$app"
