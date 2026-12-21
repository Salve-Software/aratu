#!/bin/sh
set -eu
target="${1:-aarch64-apple-ios-sim}"
root="$(cd "$(dirname "$0")/../../.." && pwd)"
app="$root/target/$target/release/Article.app"
cargo build --release -p article --target "$target" --manifest-path "$root/Cargo.toml"
rm -rf "$app"
mkdir -p "$app"
cp "$root/target/$target/release/article" "$app/article"
cp "$root/examples/article/ios/Info.plist" "$app/Info.plist"
echo "$app"
