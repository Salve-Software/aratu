#!/usr/bin/env bash
# Builds the Aratu arm with the profile apps ship with, as the bundle the runner expects.
# Usage: bundle.sh <directory for BenchAratu.app>
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../.." && pwd)"
app="$1/BenchAratu.app"

cargo build --manifest-path "$root/Cargo.toml" --profile ship -p desktop-bench
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "${CARGO_TARGET_DIR:-$root/target}/ship/desktop-bench" "$app/Contents/MacOS/BenchAratu"
cp "$here/Info.plist" "$app/Contents/Info.plist"
printf 'APPL????' > "$app/Contents/PkgInfo"
codesign --force --sign - "$app" 2>/dev/null
echo "built $app"
