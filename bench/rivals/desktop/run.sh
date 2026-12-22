#!/usr/bin/env bash
# Runs nitro-ui-desktop-bench with the Aratu, AppKit and SwiftUI apps.
# Usage: run.sh <directory for the results> [the runner's options]
# Its other apps can take part once they are built, in bench/build/rivals/desktop-bench.
set -euo pipefail

repository="https://github.com/imranbarbhuiya/nitro-ui-desktop-bench.git"
commit="5b1d75f7d5303eb6a4790ed251443b8d91c0fd37"
here="$(cd "$(dirname "$0")" && pwd)"
suite="${DESKTOP_BENCH:-$here/../../build/rivals/desktop-bench}"
mkdir -p "$1"
results="$(cd "$1" && pwd)"
shift

if [ ! -d "$suite" ]; then
    git clone --quiet "$repository" "$suite"
    git -C "$suite" checkout --quiet "$commit"
fi
if ! grep -q '"BenchAratu.app"' "$suite/runner/main.swift"; then
    ours='    AppSpec(id: "aratu", bundleName: "BenchAratu.app", executableName: "BenchAratu", extraEnv: [:]),'
    sed -i '' "s|^private let kKnownApps: \[AppSpec\] = \[\$|&\\
$ours|" "$suite/runner/main.swift"
    "$suite/runner/build.sh"
    "$suite/apps/appkit/build.sh"
    "$suite/apps/swiftui/build.sh"
fi
"$here/bundle.sh" "$suite/build/apps"
cd "$suite"
exec caffeinate -dis build/bench-runner --skip-xctrace --relax-preflight --out "$results" \
    --apps aratu,appkit,swiftui "$@"
