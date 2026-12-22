#!/bin/sh
# Checks the repository: format, structure, lints on every platform, and tests.
#   sh scripts/check.sh           everything
#   sh scripts/check.sh --lint    everything but the tests
set -eu
cd "$(dirname "$0")/.."

cargo fmt --all --check
python3 -B scripts/check_source.py
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p aratu-shell --features wgpu --all-targets -- -D warnings

installed="$(rustup target list --installed)"
for target in aarch64-apple-ios-sim aarch64-linux-android; do
    if echo "$installed" | grep -q "^$target$"; then
        cargo clippy --workspace --exclude desktop-bench --target "$target" -- -D warnings
    else
        echo "skipped $target, which is not installed"
    fi
done

if [ "${1:-}" != "--lint" ]; then
    cargo test --workspace
fi
