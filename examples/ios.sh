#!/bin/sh
# Builds the app of an example for the iOS simulator, or for another target, and prints where it is:
#   sh examples/ios.sh <package> <Name> [<target>]
set -eu
package="$1"
name="$2"
target="${3:-aarch64-apple-ios-sim}"
root="$(cd "$(dirname "$0")/.." && pwd)"
built="${CARGO_TARGET_DIR:-$root/target}/$target/release"
app="$built/$name.app"

cargo build --release -p "$package" --target "$target" --manifest-path "$root/Cargo.toml"
rm -rf "$app"
mkdir -p "$app"
cp "$built/$package" "$app/$package"
sed -e "s/@PACKAGE@/$package/g" -e "s/@NAME@/$name/g" "$root/examples/Info.plist" > "$app/Info.plist"
echo "$app"
