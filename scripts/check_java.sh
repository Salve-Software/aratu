#!/bin/sh
# Compiles all Java with every warning, against the classes that Android has and not those of the
# JDK, which has methods that a phone and the build of another app do not. Looks for what an older
# phone does not have. Then runs the tests that need no phone. Java that calls an SDK is compiled with
# an app that has it, as the example `push`.
#   sh scripts/check_java.sh
set -eu
cd "$(dirname "$0")/.."
sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
platform="$(ls -d "$sdk"/platforms/android-* | grep -v beta | sort -V | tail -n 1)"
out="target/java-check"

mkdir -p "$out"
find crates/aratu-android/tests bench/android bench/agents -name '*.java' >"$out/sources.txt"
for manifest in $(grep -L '^sdks = ' crates/*/Cargo.toml); do
    java="${manifest%/Cargo.toml}/java"
    [ ! -d "$java" ] || find "$java" -name '*.java' >>"$out/sources.txt"
done
javac -Werror -Xlint:all,-deprecation,-options,-serial -XDsuppressNotes \
    -source 11 -target 11 -encoding UTF-8 \
    --patch-module "java.base=$platform/core-for-system-modules.jar" \
    -classpath "$platform/android.jar" -d "$out/classes" @"$out/sources.txt"
python3 scripts/android_versions.py "$platform/data/api-versions.xml" "$out/classes"

for test in crates/*/tests/*Test.java; do
    package="$(sed -n 's/^package \(.*\);$/\1/p' "$test")"
    javac -XDsuppressNotes -encoding UTF-8 -classpath "$platform/android.jar" \
        -sourcepath "${test%/tests/*}/java" -d "$out/tests" "$test"
    java -classpath "$out/tests:$platform/android.jar" "$package.$(basename "$test" .java)"
done
