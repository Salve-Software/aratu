#!/bin/sh
# Has `examples/updates` take updates from a server on this computer: one that is shared little by little, one that
# breaks the app, none any more, and some while it is open. In the emulator of Android, or in the booted simulator of iOS:
#   sh crates/aratu-updates/test.sh android
#   sh crates/aratu-updates/test.sh ios
set -eu
platform="${1:-android}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
out="$root/target/updates-test/$platform"
adb="${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb"
phone="${ARATU_SIMULATOR:-booted}"
app=dev.aratu.updates
port=8099
rm -rf "$out"
mkdir -p "$out/address"
cd "$root"
export ARATU_UPDATES_KEY="$root/examples/updates/example.key"

install_android() {
    "$adb" uninstall "$app" >/dev/null 2>&1 || true
    "$adb" install "$1" >/dev/null
    "$adb" reverse "tcp:$port" "tcp:$port" >/dev/null
}
start_android() {
    "$adb" shell am force-stop "$app"
    "$adb" logcat -c
    "$adb" shell am start -W -n "$app/dev.aratu.AratuActivity" >/dev/null
}
said_android() { "$adb" logcat -d -v raw -s RustStdoutStderr; }
process_android() { "$adb" shell pidof "$app"; }
stop_android() { "$adb" shell am force-stop "$app"; }
ended_android() { "$adb" shell pidof "$app" >/dev/null || echo it is gone; }

install_ios() {
    xcrun simctl uninstall "$phone" "$app" 2>/dev/null || true
    xcrun simctl install "$phone" "$1"
}
start_ios() {
    xcrun simctl launch --console-pty --terminate-running-process "$phone" "$app" >"$out/said.txt" 2>&1 &
    launched=$!
}
said_ios() { cat "$out/said.txt"; }
process_ios() { xcrun simctl spawn "$phone" launchctl list | grep -F "UIKitApplication:$app" | cut -f 1; }
stop_ios() { xcrun simctl terminate "$phone" "$app" 2>/dev/null || true; }
ended_ios() { kill -0 "$launched" 2>/dev/null || echo it is gone; }

asked() { cat "$out/asked.txt"; }

# Waits until a command says this.
wait_for() {
    for _ in $(seq 60); do
        if "$1" | grep -qF "$2"; then
            echo "ok: $2"
            return
        fi
        sleep 0.5
    done
    echo "$1 does not say: $2" >&2
    "$1" >&2
    exit 1
}
# Starts the app, and waits until it has said all of these.
hear() {
    "start_$platform"
    for text in "$@"; do
        wait_for "said_$platform" "$text"
    done
}
expect() {
    hear "$@"
    "stop_$platform"
}
expect_end() {
    hear "$@"
    wait_for "ended_$platform" 'it is gone'
}
of_updates() { cargo aratu "$@" --package updates --base "$base" --to "$out/address"; }
update() {
    said="$1"
    shift
    UPDATE_SAYS="$said" of_updates patch "$platform" "$@"
}

built="$(cargo aratu build "$platform" --package updates)"
base="$(ls -t target/updates/updates-*-"$platform"*.base | head -n 1)"
cp -R "$built" "$out/store.${built##*.}"
"install_$platform" "$out/store.${built##*.}"
python3 -m http.server "$port" --bind 127.0.0.1 --directory "$out/address" >"$out/asked.txt" 2>&1 &
server=$!
trap 'kill $server; wait $server 2>/dev/null || true; "stop_$platform"' EXIT

# Nobody takes one that is shared with none of a hundred apps, and everybody one that is for all of them.
expect 'says "Low water at six" and runs with None'
update "High water at noon" --share 0
"start_$platform"
wait_for asked '.txt HTTP/1.1" 200'
sleep 1
"stop_$platform"
if asked | grep -F .patch; then exit 1; fi
of_updates updates share "$platform" 1 100
of_updates updates list "$platform" | grep '^1: for 100 of a hundred apps$'
expect 'runs with None' 'waits for Some(1)'
expect 'says "High water at noon" and runs with Some(1)'

# One start that ends too soon can have another reason, and two are enough.
update "It ends"
expect 'runs with Some(1)' 'waits for Some(2)'
expect_end 'says "It ends" and runs with Some(2)'
expect_end 'says "It ends" and runs with Some(2)' ', update 2 on ' 'ended without a panic'
expect 'says "Low water at six" and runs with None' ', update 2 on ' 'waits for Some(1)'
expect 'says "High water at noon" and runs with Some(1)'

# So is one panic. Whoever makes the app hears of it, with the names of the functions that came with the update.
update "It panics"
expect 'runs with Some(1)' 'waits for Some(3)'
expect_end 'says "It panics" and runs with Some(3)' 'panicked'
expect 'says "Low water at six" and runs with None' ', update 3 on ' 'panicked at' 'waits for Some(1)'
"said_$platform" >"$out/report.txt"
cargo aratu symbolicate "$out/report.txt" >"$out/named.txt"
grep 'updates::app' "$out/named.txt"
grep 'aratu_ui::' "$out/named.txt"
expect 'says "High water at noon" and runs with Some(1)'

of_updates updates withdraw "$platform" 1
expect 'runs with Some(1)' 'the update of this app is withdrawn'
expect 'says "Low water at six" and runs with None'

# An app that is open goes on with one that is urgent, and so does one that asks for it.
update "It hurries" --urgent
of_updates updates list "$platform" | grep '^4: for 100 of a hundred apps, at once$'
hear 'says "Low water at six" and runs with None' 'begins for time 1 since it opened, and 1 of this version'
process="$("process_$platform")"
wait_for "said_$platform" 'says "It hurries" and runs with Some(4)'
wait_for "said_$platform" 'begins for time 2 since it opened, and 1 of this version'
wait_for "said_$platform" 'the app goes on with update 4'
[ "$("process_$platform")" = "$process" ]
"stop_$platform"
update "Fog at dawn"
hear 'says "It hurries" and runs with Some(4)' 'begins for time 1 since it opened, and 1 of this version'
process="$("process_$platform")"
wait_for "said_$platform" 'says "Fog at dawn" and runs with Some(5)'
wait_for "said_$platform" 'the app goes on with update 5'
sleep 6 # until it has shown that it runs well
[ "$("process_$platform")" = "$process" ]
"stop_$platform"
expect 'says "Fog at dawn" and runs with Some(5)'

# One that breaks the app at once is gone at the next start, and the last one that did not comes back as fast.
update "It panics" --urgent
expect_end 'runs with Some(5)' 'says "It panics" and runs with Some(6)' 'panicked'
expect 'says "Low water at six" and runs with None' ', update 6 on ' 'says "Fog at dawn" and runs with Some(5)'
echo ok
