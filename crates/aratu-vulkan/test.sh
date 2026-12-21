#!/bin/sh
# Runs the tests on the Vulkan drivers that come with the Android emulator, under the validation
# layer, or on a connected device:
#   sh crates/aratu-vulkan/test.sh
#   sh crates/aratu-vulkan/test.sh device
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
adb="$sdk/platform-tools/adb"

on_this_machine() {
    vulkan="$sdk/emulator/lib64/vulkan"
    export DYLD_FALLBACK_LIBRARY_PATH="$vulkan" LD_LIBRARY_PATH="$vulkan"
    export VK_LAYER_PATH="$vulkan/layers" VK_INSTANCE_LAYERS=VK_LAYER_KHRONOS_validation
    out="$(mktemp)"
    trap 'rm -f "$out"' EXIT
    for driver in libkosmickrisp_icd lvp_icd vk_swiftshader_icd; do
        [ -f "$vulkan/$driver.json" ] || continue
        echo "$driver"
        if ! VK_DRIVER_FILES="$vulkan/$driver.json" cargo test --release -p aratu-vulkan \
            -- --test-threads=4 >"$out" 2>&1 || grep -q 'Validation Error\|skipping GPU' "$out"; then
            cat "$out"
            exit 1
        fi
        grep '^test result' "$out"
    done
}

on_a_device() {
    ndk="$(ls -d "$sdk"/ndk/*/toolchains/llvm/prebuilt/*/bin | sort -V | tail -1)"
    export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ndk/aarch64-linux-android30-clang"
    export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUNNER="sh $here/test.sh run"
    cargo test --release --target aarch64-linux-android -p aratu-vulkan -- --test-threads=1
}

run() {
    binary="$1"
    shift
    folder=/data/local/tmp/aratu
    "$adb" shell mkdir -p "$folder"
    "$adb" push "$binary" "$folder/test" >/dev/null
    code=0
    "$adb" shell "cd $folder && ./test $*" || code=$?
    "$adb" shell rm -r "$folder"
    exit "$code"
}

case "${1:-}" in
"") on_this_machine ;;
device) on_a_device ;;
run) shift && run "$@" ;;
*) sed -n '2,5s/^# *//p' "$0" && exit 2 ;;
esac
