#!/bin/sh
# Checks the repository: format, structure, lints on every platform, and tests.
#   sh scripts/check.sh           everything
#   sh scripts/check.sh --lint    everything but the tests
set -eu
cd "$(dirname "$0")/.."

cargo fmt --all --check
python3 -B scripts/check_source.py
python3 -B scripts/list_api.py --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p aratu-shell --features wgpu --all-targets -- -D warnings

# The build script of SQLite compiles C for Android.
sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
ndk="$(ls -d "$sdk"/ndk/*/toolchains/llvm/prebuilt/*/bin 2>/dev/null | sort -V | tail -n 1)"
export CC_aarch64_linux_android="$ndk/aarch64-linux-android30-clang"
export AR_aarch64_linux_android="$ndk/llvm-ar"

installed="$(rustup target list --installed)"
for target in aarch64-apple-ios-sim aarch64-linux-android; do
    if echo "$installed" | grep -q "^$target$"; then
        cargo clippy --workspace --exclude aratu-cli --exclude desktop-bench --target "$target" \
            -- -D warnings
    else
        echo "skipped $target, which is not installed"
    fi
done
if [ -d "$sdk/platforms" ]; then
    sh scripts/check_java.sh
else
    echo "skipped Java, as there is no Android SDK"
fi

if [ "${1:-}" != "--lint" ]; then
    cargo test --workspace
    cargo test -p aratu-metal --features stills --lib --test quads
fi
