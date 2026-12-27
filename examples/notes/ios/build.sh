#!/bin/sh
# Builds the app in Swift that shows the notes, for the simulator, and prints its path. Nothing is signed.
#   sh examples/notes/ios/build.sh
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
cd "$here/../../.."

framework="$(cargo aratu build ios --framework --package notes)"
slice="$(ls -d "$framework"/ios-*-simulator)"
app="$(dirname "$framework")/Trip.app"
rm -rf "$app"
mkdir -p "$app/Frameworks"
cp "$here/Info.plist" "$app/Info.plist"
cp -R "$slice/Notes.framework" "$app/Frameworks/"
xcrun -sdk iphonesimulator swiftc -O -swift-version 6 -parse-as-library -warnings-as-errors \
    -target "$(uname -m)-apple-ios16.0-simulator" \
    -F "$slice" -framework Notes -Xlinker -rpath -Xlinker @executable_path/Frameworks \
    -module-name Trip "$here"/*.swift -o "$app/Trip"
echo "$app"
