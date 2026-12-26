#!/bin/sh
# Compiles all Java with every warning, against the classes that Android has and not those of the
# JDK, which has methods that a phone and the build of another app do not.
#   sh scripts/check_java.sh
set -eu
cd "$(dirname "$0")/.."
sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
platform="$(ls -d "$sdk"/platforms/android-* | sort -V | tail -n 1)"
out="target/java-check"

mkdir -p "$out"
find crates/*/java crates/aratu-android/tests bench/android -name '*.java' >"$out/sources.txt"
javac -Werror -Xlint:all,-deprecation,-options,-serial -XDsuppressNotes \
    -source 11 -target 11 -encoding UTF-8 \
    --patch-module "java.base=$platform/core-for-system-modules.jar" \
    -classpath "$platform/android.jar" -d "$out/classes" @"$out/sources.txt"
