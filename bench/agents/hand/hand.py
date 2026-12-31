#!/usr/bin/env python3
"""Uses any app on an Android phone as a person does. Sizes and places are in points.

    hand.py open <package>            starts the app, or brings it to the front
    hand.py screen                    what is on the screen: each thing with its number, text and place
    hand.py tap <number>              taps what has that number in the last `screen`
    hand.py tapat <x> <y>             taps a place
    hand.py hold <number>             holds it for a second
    hand.py swipe <x> <y> <to x> <to y> [<milliseconds>]
    hand.py write <number> <text>     writes into a field
    hand.py type <text>               types on the keyboard into what is focused
    hand.py key enter|delete|tab
    hand.py back | home | shade       the gestures of the system; `shade` opens the notifications
    hand.py picture <name>            a picture of the screen, whose path it prints
    hand.py moments <number> <count> <milliseconds> <name>
                                      taps, and one picture with what is seen at each of these moments, side by side
    hand.py close <package>           leaves the app, and the system ends its process, as after some hours
    hand.py dark on|off
    hand.py letters <scale>           the size of letters that the user has set, from 1.0 to 2.0
    hand.py date <days> [<HH:MM>]     goes on by so many days, to that time; 0 for today
    hand.py clock                     what the phone says the time is
    hand.py notifications             what the notifications say
    hand.py alarms <package>          when the app has asked the system to wake it
    hand.py errors <package>          crashes since the phone was started
    hand.py start | stop              puts the hand on the phone and wakes it, which any of them does by itself

The phone is the one that `adb` finds, or that of ANDROID_SERIAL. HAND_PICTURES is the folder of the pictures.
"""

import base64
import datetime
import os
import pathlib
import re
import socket
import subprocess
import sys
import time

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent.parent
SDK = pathlib.Path(os.environ.get("ANDROID_HOME", pathlib.Path.home() / "Library/Android/sdk"))
PICTURES = pathlib.Path(os.environ.get("HAND_PICTURES", ROOT / "target/hand/pictures"))
PORT = 9127
KEYS = {"enter": 66, "delete": 67, "tab": 61}
PLAIN = ("open", "tap", "tapat", "hold", "back", "home", "shade", "write", "type")
OF_THE_SYSTEM = ("android", "com.android.systemui", "com.google.android.gms")


def adb(*command):
    return subprocess.run([SDK / "platform-tools/adb", *command], capture_output=True, text=True)


def ask(*parts, patience=40):
    with socket.create_connection(("127.0.0.1", PORT), timeout=patience) as door:
        door.sendall(("\t".join(map(str, parts)) + "\n").encode())
        told = b""
        while part := door.recv(65536):
            told += part
    told = told.decode()
    if told.startswith("FAILED"):
        sys.exit(told)
    return told


def shell(command):
    return ask("shell", command).strip()


def is_there():
    try:
        return ask("ping", patience=3) == "ok"
    except OSError:
        return False


def start():
    if is_there():
        return
    apk = ROOT / "target/hand/hand.apk"
    if not apk.is_file():
        apk.parent.mkdir(parents=True, exist_ok=True)
        packs = ["sh", ROOT / "scripts/apk.sh", apk, HERE / "AndroidManifest.xml", HERE]
        subprocess.run(packs, check=True, stdout=subprocess.DEVNULL)
    if "Success" not in adb("install", "-r", apk).stdout:
        sys.exit("there is no phone, or it takes no app: see `adb devices`")
    adb("forward", f"tcp:{PORT}", f"tcp:{PORT}")
    wakes = [SDK / "platform-tools/adb", "shell", "am", "instrument", "-w", "dev.hand/.Hand"]
    subprocess.Popen(wakes, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    for _ in range(60):
        time.sleep(0.5)
        if is_there():
            return
    sys.exit("the hand does not answer")


def save(name, encoded):
    PICTURES.mkdir(parents=True, exist_ok=True)
    file = PICTURES / f"{name}.png"
    file.write_bytes(base64.b64decode(encoded))
    return file


def close(package):
    ask("home")
    time.sleep(1.5)
    shell(f"am kill {package}")
    time.sleep(0.5)
    return "it still runs in the background" if shell(f"pidof {package}") else "closed"


def go_to(days, at=None):
    shell("settings put global auto_time 0")
    then = datetime.datetime.fromtimestamp(int(shell("date +%s"))) + datetime.timedelta(days=int(days))
    if at:
        hour, minute = map(int, at.split(":"))
        then = then.replace(hour=hour, minute=minute, second=0)
    shell(f"cmd alarm set-time {int(then.timestamp() * 1000)}")
    return shell("date")


def notifications():
    for record in re.split(r"\n    NotificationRecord\(", shell("dumpsys notification --noredact"))[1:]:
        package = re.search(r"pkg=(\S+)", record)
        texts = re.findall(r"android\.(title|text|bigText)=String \((.*)\)", record)
        if package and texts and package[1] not in OF_THE_SYSTEM:
            yield f"{package[1]} {dict(texts)}"


def alarms(package):
    lines = shell("dumpsys alarm").split("\n")
    for at, line in enumerate(lines):
        if package in line and re.search(r"(RTC|ELAPSED)\S* #\d+: Alarm\{", line):
            when = next((it.strip() for it in lines[at : at + 8] if "origWhen" in it), "")
            yield f"{line.strip()[:150]} | {when[:170]}"


def perform(command, *rest):
    if command == "start":
        return "ready"
    if command == "screen":
        return ask("screen")
    if command in PLAIN:
        told = ask(command, *rest)
        time.sleep(0.5)
        return told
    if command == "swipe":
        told = ask("swipe", *[*rest, "300"][:5])
        time.sleep(0.6)
        return told
    if command == "key":
        return ask("key", KEYS[rest[0]])
    if command == "picture":
        return save(rest[0], ask("picture", 420))
    if command == "moments":
        *where, name = rest
        times, encoded = ask("moments", *where, 260).split("\n", 1)
        return f"after {times}milliseconds: {save(name, encoded)}"
    if command == "close":
        return close(*rest)
    if command == "dark":
        shell(f"cmd uimode night {'yes' if rest[0] == 'on' else 'no'}")
        time.sleep(1)
        return "ok"
    if command == "letters":
        shell(f"settings put system font_scale {float(rest[0])}")
        time.sleep(1.5)
        return "ok"
    if command == "date":
        return go_to(*rest)
    if command == "clock":
        return shell("date")
    if command == "notifications":
        return "\n".join(notifications()) or "none"
    if command == "alarms":
        return "\n".join(alarms(*rest)) or "none"
    if command == "errors":
        return shell("logcat -d -b crash")[-3000:] or "none"
    return sys.exit(__doc__)


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    if sys.argv[1] == "stop":
        print(ask("end") if is_there() else "ok")
        return
    start()
    print(perform(*sys.argv[1:]))


main()
