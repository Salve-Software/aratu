#!/bin/sh
# Builds the native Android app and prints the path of its APK:
#   sh bench/android/bundle.sh
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
out="$(cd "$here/.." && pwd)/build/android"
mkdir -p "$out"
sh "$here/../../examples/apk.sh" "$out/views-mail.apk" "$here/AndroidManifest.xml" "$here/views-mail"
