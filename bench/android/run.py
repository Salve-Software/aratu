#!/usr/bin/env python3
"""Runs the same inbox in Aratu and in Android Views on a device and compares the processes.

Each app throws its own list every four seconds, so nothing has to touch the screen. The one of Aratu
is built with its script inside; the native one gets it from the intent.

    python3 bench/android/run.py --reps 5 --seconds 10
"""

import argparse
import os
import pathlib
import re
import statistics
import subprocess
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
SDK = pathlib.Path(os.environ.get("ANDROID_HOME", pathlib.Path.home() / "Library/Android/sdk"))
ADB = str(SDK / "platform-tools" / "adb")
SPEED = 3000
ARMS = {
    "aratu": ("dev.aratu.mail", "dev.aratu.mail/dev.aratu.AratuActivity", []),
    "views": (
        "dev.aratu.bench.views",
        "dev.aratu.bench.views/.InboxActivity",
        ["--ef", "fling", str(SPEED)],
    ),
}
ROWS = [
    ("Start, ms", "start", "{:.0f}"),
    ("Frames shown, a second", "frames", "{:.1f}"),
    ("Process CPU, ms a frame", "frame_cpu", "{:.1f}"),
    ("Process CPU, ms a second", "cpu", "{:.0f}"),
    ("SurfaceFlinger CPU, ms a second", "flinger", "{:.0f}"),
    ("Memory, PSS, MB", "pss", "{:.1f}"),
    ("APK, MB", "apk", "{:.2f}"),
]


def adb(*args):
    return subprocess.run([ADB, *args], capture_output=True, text=True).stdout


def cpu_ms(pid):
    fields = adb("shell", "cat", f"/proc/{pid}/stat").rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) * 10


def pss_mb(package):
    total = re.search(r"TOTAL PSS:\s+(\d+)", adb("shell", "dumpsys", "meminfo", package))
    return int(total.group(1)) / 1024


def timestats(*args):
    return adb("shell", "dumpsys", "SurfaceFlinger", "--timestats", *args)


def frames_shown(package):
    layers = timestats("-dump", "-maxlayers", "32").split("\n\n")
    counts = (re.search(r"totalFrames = (\d+)", layer) for layer in layers if package in layer)
    return max((int(count.group(1)) for count in counts if count), default=0)


def sample(arm, seconds):
    package, activity, extras = ARMS[arm]
    adb("shell", "am", "force-stop", package)
    time.sleep(1.0)
    out = adb("shell", "am", "start", "-W", "-n", activity, *extras)
    row = {"start": int(re.search(r"TotalTime: (\d+)", out).group(1))}
    time.sleep(1.5)
    pid = adb("shell", "pidof", package).strip()
    flinger = adb("shell", "pidof", "surfaceflinger").strip()
    timestats("-clear", "-enable")
    before, began = (cpu_ms(pid), cpu_ms(flinger)), time.monotonic()
    time.sleep(seconds)
    after, passed = (cpu_ms(pid), cpu_ms(flinger)), time.monotonic() - began
    shown = frames_shown(package)
    timestats("-disable")
    row["cpu"], row["flinger"] = ((b - a) / passed for a, b in zip(before, after))
    row["frames"], row["frame_cpu"] = shown / passed, (after[0] - before[0]) / max(shown, 1)
    row["pss"] = pss_mb(package)
    adb("shell", "am", "force-stop", package)
    return row


def install():
    environment = {**os.environ, "ARATU_SCRIPT": f"fling {SPEED}"}
    builds = {
        "aratu": ["sh", "examples/mail/android/bundle.sh"],
        "views": ["sh", "bench/android/bundle.sh"],
    }
    sizes = {}
    for arm, command in builds.items():
        out = subprocess.run(command, cwd=ROOT, env=environment, capture_output=True, text=True, check=True)
        apk = out.stdout.strip().split("\n")[-1]
        adb("install", "-r", apk)
        sizes[arm] = pathlib.Path(apk).stat().st_size / 2**20
    return sizes


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--reps", type=int, default=5)
    parser.add_argument("--seconds", type=float, default=10)
    args = parser.parse_args()
    sizes = install()
    for arm in ARMS:
        sample(arm, 1)
    samples = {arm: [] for arm in ARMS}
    for rep in range(args.reps):
        for arm in list(ARMS) if rep % 2 == 0 else list(reversed(ARMS)):
            samples[arm].append({**sample(arm, args.seconds), "apk": sizes[arm]})
    print(f"{args.seconds:.0f} s, {args.reps} interleaved repetitions; median (minimum to maximum)\n")
    print("| Measure | " + " | ".join(samples) + " |")
    print("| --- |" + " ---: |" * len(samples))
    for title, key, form in ROWS:
        cells = []
        for rows in samples.values():
            values = [row[key] for row in rows]
            ends = [form.format(edge(values)) for edge in (statistics.median, min, max)]
            cells.append(f"{ends[0]} ({ends[1]} to {ends[2]})")
        print(f"| {title} | " + " | ".join(cells) + " |")


if __name__ == "__main__":
    main()
