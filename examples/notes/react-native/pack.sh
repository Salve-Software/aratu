#!/bin/sh
# Builds the notes for both phones and puts them in this package, which a React Native app installs then
# with `npm install --install-links <this folder>`.
#   sh examples/notes/react-native/pack.sh [<profile>]
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
cd "$here/../../.."

profile="${1:-ship}"
for_ios="$(cargo aratu build ios --library --package notes --profile "$profile")"
for_android="$(cargo aratu build android --library --package notes --profile "$profile")"
rm -rf "$here/ios/Notes.xcframework" "$here/android/libs"
mkdir "$here/android/libs"
cp -R "$for_ios" "$here/ios/"
cp "$for_android" "$here/android/libs/"
