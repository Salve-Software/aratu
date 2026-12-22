#!/bin/sh
# Builds the Aratu app of xplat-benchmarks with the `ship` profile and prints its path:
#   XPLAT_BENCHMARKS=<clone> sh bench/rivals/xplat/bundle.sh ios|android
set -eu
cd "$(dirname "$0")/../../.."
exec cargo aratu build "$1" --package xplat-bench --profile ship
