#!/bin/sh
set -eu
target="${1:-aarch64-apple-ios-sim}"
root="$(cd "$(dirname "$0")/../../.." && pwd)"
app="$root/target/$target/release/Mail.app"
cargo build --release -p mail --target "$target" --manifest-path "$root/Cargo.toml"
rm -rf "$app"
mkdir -p "$app"
cp "$root/target/$target/release/mail" "$app/mail"
cp "$root/examples/mail/ios/Info.plist" "$app/Info.plist"
echo "$app"
