#!/bin/sh
# Runs a program built for Android on a connected device or an emulator, for cargo:
#   CARGO_TARGET_AARCH64_LINUX_ANDROID_RUNNER="sh scripts/run_on_android.sh"
set -eu
adb="${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb"
folder=/data/local/tmp/aratu
binary="$1"
shift
"$adb" shell mkdir -p "$folder"
"$adb" push "$binary" "$folder/test" >/dev/null
code=0
"$adb" shell "cd $folder && ./test $*" || code=$?
"$adb" shell rm -r "$folder"
exit "$code"
