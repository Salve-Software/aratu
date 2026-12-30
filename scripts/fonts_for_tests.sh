#!/bin/sh
# Leaves a machine of the CI with one font, whose letters are about as wide as those of a phone, and brings a Vulkan
# driver that needs no GPU.
#   sh scripts/fonts_for_tests.sh
set -eu
[ "${CI:-}" = true ] || { echo "it takes the other fonts away, so it is for the CI alone" >&2; exit 1; }
sudo rm -rf /usr/share/fonts/*
sudo apt-get update --quiet
sudo apt-get install --yes --reinstall --no-install-recommends fonts-ubuntu mesa-vulkan-drivers libvulkan1
