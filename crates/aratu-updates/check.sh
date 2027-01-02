#!/bin/sh
# Builds `examples/updates` as for a store, and makes an update of a word in it, but none that would lose what the app
# has kept. No phone is needed for that:
#   sh crates/aratu-updates/check.sh android
set -eu
platform="${1:-android}"
cd "$(dirname "$0")/../.."
out="$PWD/target/updates-check/$platform"
rm -rf "$out"
mkdir -p "$out"
export ARATU_UPDATES_KEY="$PWD/examples/updates/example.key"
cargo aratu build "$platform" --package updates
UPDATE_SAYS="High water at noon" cargo aratu patch "$platform" --package updates --to "$out" 2>&1 | tee "$out/told.txt"
grep -q 'Changed [1-9] of [0-9]* functions' "$out/told.txt"
size="$(cat "$out"/*-1.patch | wc -c)"
if [ "$size" -gt 10000 ]; then
    echo "one word is an update of $size bytes" >&2
    exit 1
fi
if UPDATE_SAYS="It forgets" cargo aratu patch "$platform" --package updates --to "$out" >"$out/refused.txt" 2>&1; then
    echo "an update was made that cannot read what the app of the store keeps" >&2
    exit 1
fi
grep '"starts": the update cannot read what the app of the store keeps' "$out/refused.txt"
grep '"starts": the app of the store cannot read what the update keeps' "$out/refused.txt"
