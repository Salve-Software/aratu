#!/bin/sh
# Checks the repository: format, structure, lints on every platform, and tests.
#   sh scripts/check.sh            everything
#   sh scripts/check.sh --lint     everything but the tests
#   sh scripts/check.sh <part>…    some of it, as the CI does on several machines at once. The parts are
#       source java lint-macos lint-ios lint-android lint-linux
#       test-engine test-ui test-examples test-pixels test-as-data test-ui-as-data test-ui-as-update app-android
#       app-update app-apple
set -eu
cd "$(dirname "$0")/.."

sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
ndk="$(ls -d "$sdk"/ndk/*/toolchains/llvm/prebuilt/*/bin 2>/dev/null | sort -V | tail -n 1)"
export CC_aarch64_linux_android="$ndk/aarch64-linux-android30-clang"
export AR_aarch64_linux_android="$ndk/llvm-ar"

lint_for() {
    target="$1"
    shift
    if rustup target list --installed | grep -q "^$target$"; then
        cargo clippy --workspace "$@" --target "$target" -- -D warnings
    else
        echo "skipped $target, which is not installed"
    fi
}

# The options of cargo for the packages of these manifests.
packages_of() {
    for manifest in "$@"; do
        printf -- '--package %s ' "$(sed -n 's/^name = "\(.*\)"$/\1/p' "$manifest" | head -n 1)"
    done
}

run_part() {
    echo "== $1"
    case "$1" in
        source)
            cargo fmt --all --check
            python3 -B scripts/check_source.py
            python3 -B scripts/list_api.py --check
            python3 -B scripts/release_test.py
            python3 -B scripts/cost_test.py
            python3 -B scripts/plan_test.py
            ;;
        java)
            if [ -d "$sdk/platforms" ]; then
                sh scripts/check_java.sh
            else
                echo "skipped Java, as there is no Android SDK"
            fi
            ;;
        lint-macos)
            cargo clippy --workspace --all-targets -- -D warnings
            cargo clippy -p aratu-shell --features wgpu --all-targets -- -D warnings
            ;;
        lint-ios) lint_for aarch64-apple-ios-sim --exclude aratu-cli --exclude desktop-bench ;;
        lint-android) lint_for aarch64-linux-android --exclude aratu-cli --exclude desktop-bench ;;
        lint-linux) lint_for x86_64-unknown-linux-gnu ;;
        test-engine)
            without_ui="$(grep -L aratu-ui crates/*/Cargo.toml | grep -v -e aratu-metal -e aratu-text)"
            cargo test --no-fail-fast $(packages_of $without_ui)
            ;;
        test-ui) cargo test --no-fail-fast $(packages_of $(grep -l aratu-ui crates/*/Cargo.toml)) ;;
        test-examples)
            cargo test --no-fail-fast $(packages_of examples/*/Cargo.toml bench/rivals/*/Cargo.toml)
            ;;
        test-pixels)
            cargo test --package aratu-metal --package aratu-text --no-fail-fast
            cargo test --package aratu-metal --no-fail-fast --features stills --lib --test quads
            ;;
        test-as-data)
            CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
                cargo test --release --package aratu-interpreter
            python3 -B scripts/as_data.py aratu-layout aratu-reactive aratu-scene aratu-vector
            ;;
        test-ui-as-data) python3 -B scripts/as_data.py aratu-ui ;;
        test-ui-as-update)
            last="$(git ls-remote --tags --refs --sort=v:refname origin 'v*' | sed 's|.*/||' | grep -v -e - | tail -n 1)"
            git fetch --quiet --depth 1 origin "refs/tags/$last:refs/tags/$last"
            python3 -B scripts/as_data.py aratu-ui --from "$last"
            ;;
        app-android)
            cargo aratu build android --package services --profile ship
            cargo aratu build android --store --package services --profile ship
            cargo aratu build android --package push --profile quick
            cargo aratu build android --package shopping --profile quick
            ;;
        app-update) sh crates/aratu-updates/check.sh android ;;
        app-apple)
            cargo aratu build desktop --package services --profile quick
            cargo aratu build ios --package shopping --profile quick
            cargo aratu build ios --store --package services --profile ship
            ;;
        *)
            echo "no part is called $1" >&2
            exit 2
            ;;
    esac
}

lints="source lint-macos lint-ios lint-android lint-linux java"
case "${1:-}" in
    '') set -- $lints test-engine test-ui test-examples test-pixels ;;
    --lint) set -- $lints ;;
esac
for part in "$@"; do
    run_part "$part"
done
