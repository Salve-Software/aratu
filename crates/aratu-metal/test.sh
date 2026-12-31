#!/bin/sh
# Runs the tests of this crate on the booted iOS simulator, and those that drive an example from
# inside its process: `mail`, `notes`, `services`, `components`, `samples` and `gallery` as a screen
# reader does, and `views`, `browser`, `chat`, `samples`, `form`, `drawing` and `shopping` with fingers. The last one
# is an app in Swift that shows the notes among screens of its own.
#   sh crates/aratu-metal/test.sh
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
phone="${ARATU_SIMULATOR:-booted}"
out="$root/target/aarch64-apple-ios-sim/app-tests"
mkdir -p "$out"

CARGO_TARGET_AARCH64_APPLE_IOS_SIM_RUNNER="xcrun simctl spawn $phone" \
    cargo test --release -p aratu-metal --target aarch64-apple-ios-sim \
    --manifest-path "$root/Cargo.toml" --lib --test net --test quads --test text

cd "$root"
run_inside() {
    run_inside_app "$1" "$(cargo aratu build ios --package "$1")" "$2" "${3:-}"
}
run_inside_app() {
    example="$1"
    app="$2"
    library="$out/$example.dylib"
    xcrun -sdk iphonesimulator clang -dynamiclib -fobjc-arc -O1 -Wall -Wextra \
        -target arm64-apple-ios17.0-simulator -framework UIKit -framework CoreGraphics \
        -framework WebKit "$3" -o "$library"
    # An app comes back to the screen where it was left.
    xcrun simctl uninstall "$phone" "dev.aratu.$example"
    xcrun simctl install "$phone" "$app"
    if [ -n "${4:-}" ]; then
        xcrun simctl privacy "$phone" grant "$4" "dev.aratu.$example"
    fi
    open_with_test
}
open_with_test() {
    SIMCTL_CHILD_DYLD_INSERT_LIBRARIES="$library" xcrun simctl launch --console \
        --terminate-running-process "$phone" "dev.aratu.$example" | tee "$out/$example.txt"
    grep -q '^ok$' "$out/$example.txt"
}
run_inside mail "$here/tests/accessibility/accessibility.m"
run_inside notes "$here/tests/accessibility/named_actions.m"
run_inside notes "$here/tests/styles.m"
run_inside services "$here/tests/accessibility/during_a_call.m"
run_inside services "$here/tests/files.m"
run_inside services "$here/tests/links.m"
run_inside services "$here/tests/owner.m"
run_inside services "$here/tests/people.m"
run_inside services "$here/tests/pictures.m" photos-add
xcrun simctl location "$phone" start --speed=30 -- -27.5954,-48.5480 -27.6954,-48.5480
run_inside services "$here/tests/place.m" location
xcrun simctl location "$phone" clear

# The film comes from this computer. The app ends before it is there, and the system wakes it to put the
# film in its place.
python3 crates/aratu-transfers/tests/slow_server.py 8123 &
server=$!
trap 'kill "$server" 2>/dev/null || true' EXIT
run_inside services "$here/tests/transfers.m"
folder="$(xcrun simctl get_app_container "$phone" dev.aratu.services data)/Library/dev.aratu.services"
for _ in $(seq 60); do
    if [ -f "$folder/films/trailer.mp4" ]; then
        break
    fi
    sleep 0.5
done
[ -f "$folder/films/trailer.mp4" ]
open_with_test
kill "$server"

run_inside components "$here/tests/appearance.m"
run_inside components "$here/tests/accessibility/tabs.m"
run_inside samples "$here/tests/bar_icons.m"
run_inside components "$here/tests/passwords.m"
run_inside components "$here/tests/paste_button.m"
run_inside gallery "$here/tests/materials.m"
run_inside samples "$here/tests/lottie.m"
run_inside samples "$here/tests/board.m"
run_inside views "$here/tests/native_drags.m"
xcrun simctl spawn "$phone" defaults write com.apple.keyboard.preferences \
    AutomaticMinimizationEnabled -bool false
run_inside browser "$here/tests/page_keyboard.m"
run_inside views "$here/tests/native_field.m"
run_inside chat "$here/tests/first_keyboard.m"
run_inside chat "$here/tests/keyboard_drag.m"
run_inside chat "$here/tests/keyboard_hidden.m"
run_inside samples "$here/tests/over_keyboard.m"
run_inside form "$here/tests/fields.m"
run_inside drawing "$here/tests/pen.m"
run_inside shopping "$here/tests/widgets.m"

# An app in Swift that shows screens of Aratu among its own.
trip="$(sh examples/notes/ios/build.sh)"
for test in screens drags exit; do
    run_inside_app trip "$trip" "$here/tests/host/$test.m"
done
