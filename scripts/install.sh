#!/bin/sh
# Puts the tool of Aratu beside cargo, of the last version or of the one that is named:
#   curl -fsSL https://raw.githubusercontent.com/Salve-Software/aratu/main/scripts/install.sh | sh
#   curl -fsSL https://raw.githubusercontent.com/Salve-Software/aratu/main/scripts/install.sh | sh -s -- 0.2.0-beta.1
set -eu

fail() {
    echo "$1" >&2
    exit 1
}

# In a function, so that nothing runs if only a part of this file arrives.
install() {
    versions="${ARATU_VERSIONS:-https://github.com/Salve-Software/aratu/releases}"
    folder="${CARGO_HOME:-$HOME/.cargo}/bin"
    [ -d "$folder" ] || fail "There is no $folder. Aratu needs Rust: https://rustup.rs"
    case "$(uname -s) $(uname -m)" in
        "Darwin arm64") target=aarch64-apple-darwin ;;
        "Darwin x86_64") target=x86_64-apple-darwin ;;
        "Linux aarch64") target=aarch64-unknown-linux-gnu ;;
        "Linux x86_64") target=x86_64-unknown-linux-gnu ;;
        MINGW*" x86_64" | MSYS*" x86_64") target=x86_64-pc-windows-msvc ;;
        *) fail "The tool is not built for this computer. The page of each version tells how cargo does it: $versions" ;;
    esac
    if [ $# -gt 0 ]; then
        address="$versions/download/v${1#v}/aratu-$target.tar.gz"
    else
        address="$versions/latest/download/aratu-$target.tar.gz"
    fi

    parts="$(mktemp -d)"
    trap 'rm -rf "$parts"' EXIT
    curl --fail --silent --show-error --location --connect-timeout 20 --speed-limit 1 --speed-time 30 \
        "$address" --output "$parts/packed" || fail "Cannot get $address"
    mkdir "$parts/tool"
    tar -xzf "$parts/packed" -C "$parts/tool"
    mv "$parts/tool"/aratu* "$folder/"
    echo "$("$folder/aratu" --version) is in $folder"
}

install "$@"
