#!/bin/sh
exec sh "$(dirname "$0")/../../ios.sh" mail Mail "$@"
