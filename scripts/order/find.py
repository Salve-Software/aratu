#!/usr/bin/env python3
"""Finds the functions that run in the examples, on the Android emulator, for `aratu build` to put
them side by side in the library of an app (ADR-0079). It takes some ten minutes.

    python3 scripts/order/find.py
"""

import bisect
import os
import pathlib
import re
import subprocess
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
HERE = pathlib.Path(__file__).resolve().parent
LIST = ROOT / "crates/aratu-cli/src/order/android.txt"
WORK = ROOT / "target/order"
SDK = pathlib.Path(os.environ.get("ANDROID_HOME", pathlib.Path.home() / "Library/Android/sdk"))
ADB = str(SDK / "platform-tools/adb")
TARGET = "aarch64-linux-android"
SECONDS = 13
START = ("mail", "--auto --fling 3000")
SMALL = "starter"
OTHERS = [
    ("mail", "--auto"),
    ("form", "--auto"),
    ("article", "--auto --edit"),
    ("tasks", "--auto"),
    ("photo", "--auto"),
    ("chat", "--auto"),
    ("gallery", "--auto"),
    ("cards", "--auto"),
    ("components", ""),
]
ROUNDS = 3
ALWAYS = ["-C", "symbol-mangling-version=v0", "-C", "link-arg=-Wl,-z,max-page-size=16384"]
TELLS_ITS_FUNCTIONS = [
    "-C", "passes=sancov-module",
    "-C", "llvm-args=-sanitizer-coverage-level=1",
    "-C", "llvm-args=-sanitizer-coverage-trace-pc-guard",
]
TOUCHES = [
    "swipe 540 1700 540 700 120",
    "swipe 540 700 540 1700 120",
    "tap 540 900",
    "swipe 540 1200 540 1200 700",
    "text tide",
    "keyevent KEYCODE_BACK",
]
FUNCTION = re.compile(r"^([0-9a-f]+) ([0-9a-f]+) [tT] (\S+)$")


def run(*command, **options):
    done = subprocess.run([str(part) for part in command], cwd=ROOT, capture_output=True, text=True, **options)
    if done.returncode:
        raise SystemExit(f"{command[0]}: {done.stderr[-2000:]}")
    return done.stdout


def compilers():
    newest = max((SDK / "ndk").glob("*/toolchains"), key=lambda path: [int(part) for part in path.parent.name.split(".")])
    return next(newest.glob("llvm/prebuilt/*/bin"))


def build(package, options, teller, flags):
    WORK.mkdir(parents=True, exist_ok=True)
    part = WORK / f"{teller}.o"
    run(compilers() / f"{TARGET}30-clang", "-O2", "-fPIC", "-fno-stack-protector", "-mno-outline-atomics", "-c", HERE / f"{teller}.c", "-o", part)
    flags = [*ALWAYS, *flags, "-C", f"link-arg={part}", "-C", "link-arg=-llog"]
    directory = WORK / teller
    environment = {
        **os.environ,
        "ARATU_SCRIPT": options,
        "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags),
        "CARGO_TARGET_DIR": str(directory),
    }
    apk = run(ROOT / "target/debug/aratu", "build", "android", "--package", package, "--profile", "ship", env=environment)
    return apk.strip(), directory / TARGET / "ship" / f"lib{package}.so"


def functions_of(library):
    """The functions of a library by address, and the address of each name."""
    lines = run(compilers() / "llvm-nm", "-n", "-S", library).splitlines()
    found = [(int(m[1], 16), int(m[2], 16), m[3]) for m in map(FUNCTION.match, lines) if m]
    return found, {name: (start, start + size) for start, size, name in found}


def addresses_that_ran(package, apk):
    """Distances from the function that told them, in the order they first ran."""
    app = f"dev.aratu.{package}"
    run(ADB, "install", "--no-incremental", "-r", apk)
    run(ADB, "logcat", "-G", "16M")
    run(ADB, "logcat", "-c")
    run(ADB, "shell", "am", "start", "-W", "-S", "-n", f"{app}/dev.aratu.AratuActivity")
    time.sleep(3)
    for touch in TOUCHES:
        run(ADB, "shell", "input", *touch.split())
        time.sleep(0.8)
    time.sleep(SECONDS - 3 - len(TOUCHES) * 0.8)
    for _ in range(20):
        told = run(ADB, "logcat", "-d", "-v", "raw", "-s", "aratu-ran").split()
        if "end" in told:
            break
        time.sleep(1)
    run(ADB, "shell", "am", "force-stop", app)
    return [int(word) for word in told if re.fullmatch(r"-?\d+", word)]


def names_at(addresses, found):
    starts = [start for start, _, _ in found]
    names = {}
    for address in addresses:
        start, size, name = found[bisect.bisect_right(starts, address) - 1]
        if start <= address <= start + size:
            names.setdefault(name)
    return list(names)


def functions_that_ran(package, options):
    apk, library = build(package, options, "functions", TELLS_ITS_FUNCTIONS)
    found, places = functions_of(library)
    here = places["__sanitizer_cov_trace_pc_guard"][0]
    return names_at([here + away for away in addresses_that_ran(package, apk)], found)


def end_of_ordered(library, found):
    """Where the functions in order end: functions with the same code are at the same address."""
    lists = library.parent.rglob(f"{library.stem}.order")
    order = set(max(lists, key=lambda path: path.stat().st_mtime).read_text().split())
    in_order = {start for start, _, name in found if name in order}
    return next(start for start, _, _ in found if start not in in_order)


def functions_out_of_order(package, options):
    apk, library = build(package, options, "pages", [])
    found, places = functions_of(library)
    end = end_of_ordered(library, found)
    here = places["aratu_page_closed"][0]
    opened = [here + away for away in addresses_that_ran(package, apk)]
    return names_at([address for address in opened if address >= end], found)


def crates_of(library):
    names = run(compilers() / "llvm-nm", "--demangle", library)
    return set(re.findall(r"(?<![\w:])([a-z_]\w*)::", names))


def how_many_are_in_order_in_a_small_app():
    """What `scripts/cost.py` compares later apps with, to tell when the list got old."""
    directory = WORK / "small"
    environment = {**os.environ, "CARGO_TARGET_DIR": str(directory)}
    run(ROOT / "target/debug/aratu", "build", "android", "--package", SMALL, "--profile", "ship", env=environment)
    order = directory / TARGET / f"ship/deps/lib{SMALL}.order"
    return len(order.read_text().splitlines())


def write(starts, others, crates, in_small_app=0):
    apps = sorted({package for package, _ in [START, *OTHERS]} | {"support"})
    is_named = lambda name: not name.startswith("OUTLINED_FUNCTION_")
    lines = [
        "apps " + " ".join(apps),
        "crates " + " ".join(sorted(name for name in crates if name not in apps)),
        f"{SMALL} {in_small_app}",
        *filter(is_named, starts),
        "the app",
        *(name for name in others if is_named(name) and name not in set(starts)),
    ]
    LIST.write_text("\n".join(lines) + "\n")
    run("cargo", "build", "--quiet", "--package", "aratu-cli")


def main():
    run("cargo", "build", "--quiet", "--package", "aratu-cli")
    starts, others, crates = functions_that_ran(*START), [], set()
    print(START, len(starts), "functions", flush=True)
    for app in OTHERS:
        others += functions_that_ran(*app)
        crates |= crates_of(WORK / "functions" / TARGET / "ship" / f"lib{app[0]}.so")
        print(app, len(set(others) - set(starts)), "functions more", flush=True)
    write(starts, others, crates)
    for _ in range(ROUNDS):
        missed = functions_out_of_order(*START)
        print("missed", len(missed), flush=True)
        starts += missed
        write(starts, others, crates)
    write(starts, others, crates, how_many_are_in_order_in_a_small_app())


if __name__ == "__main__":
    main()
