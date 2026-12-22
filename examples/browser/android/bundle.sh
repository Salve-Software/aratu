#!/bin/sh
here="$(cd "$(dirname "$0")" && pwd)"
exec sh "$here/../../android.sh" browser Browser "$here/AndroidManifest.xml"
