#!/bin/sh
# Builds a native arm for the iOS simulator with `swiftc` and prints the bundle:
#   sh bench/ios/bundle.sh uikit-mail
set -eu
name="$1"
here="$(cd "$(dirname "$0")" && pwd)"
app="$here/../build/ios/$name.app"
rm -rf "$app"
mkdir -p "$app"
parse=""
[ -f "$here/$name/main.swift" ] || parse="-parse-as-library"
# shellcheck disable=SC2086
xcrun -sdk iphonesimulator swiftc -O -wmo $parse -target arm64-apple-ios17.0-simulator \
    "$here/../article.swift" "$here/../cards.swift" "$here/content.swift" "$here/$name"/*.swift -o "$app/$name"
sed -e "s/@NAME@/$name/g" "$here/Info.plist" > "$app/Info.plist"
echo "$(cd "$app" && pwd)"
