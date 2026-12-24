#!/usr/bin/env python3
"""Runs the same screens in Aratu and in Android Views on a device and compares the processes.

Each app throws its own page every four seconds, or writes in it, so nothing has to touch the screen.
Aratu's app is built with its options; the native one gets them from the intent.

    python3 bench/android/run.py --reps 5 --seconds 10
    python3 bench/android/run.py --suite article
"""

import argparse
import contextlib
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
FLING = ["--ef", "fling", str(SPEED)]
# For each scenario: the options of Aratu's app, and the native activity with its extras.
SUITES = {
    "mail": {
        "example": "mail",
        "scenarios": {"fling": (f"--auto --fling {SPEED}", ".InboxActivity", FLING)},
    },
    "article": {
        "example": "article",
        "scenarios": {
            "whole": (f"--auto --whole --fling {SPEED}", ".ArticleActivity", FLING),
            "labels": (
                f"--auto --fling {SPEED}",
                ".ArticleActivity",
                [*FLING, "--ez", "labels", "true"],
            ),
            "written": ("--auto --edit", ".ArticleActivity", ["--ez", "edit", "true"]),
        },
    },
    "cards": {
        "example": "cards",
        "scenarios": {"dealt": ("--auto", ".CardsActivity", [])},
    },
}
VIEWS = "dev.aratu.bench.views"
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


def frames_shown():
    """The frames of the screen, on which only the app moves. An app may be made of many layers."""
    return int(re.search(r"totalFrames = (\d+)", timestats("-dump", "-maxlayers", "1")).group(1))


@contextlib.contextmanager
def processors_at_full_speed():
    """Keeps the processors of an emulator busy with loops of the lowest priority.

    A computer moves an emulator with little to do to its slow cores, and there the app that works
    less takes longer. A phone is left alone, for the loops would heat it.
    """
    if adb("shell", "getprop", "ro.boot.qemu").strip() != "1":
        yield
        return
    name = "keep-processors-busy"
    for processor in range(int(adb("shell", "nproc"))):
        loop = f"taskset {1 << processor:x} nice -n 19 sh -c 'while :; do :; done' {name}"
        adb("shell", f"nohup {loop} > /dev/null 2>&1 &")
    try:
        yield
    finally:
        adb("shell", "pkill", "-f", name)


def sample(arm, seconds):
    package, activity, extras = arm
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
    shown = frames_shown()
    timestats("-disable")
    row["cpu"], row["flinger"] = ((b - a) / passed for a, b in zip(before, after))
    row["frames"], row["frame_cpu"] = shown / passed, (after[0] - before[0]) / max(shown, 1)
    row["pss"] = pss_mb(package)
    adb("shell", "am", "force-stop", package)
    return row


def install(command, script=""):
    """Builds and installs an app, and returns the size of its APK in MB."""
    environment = {**os.environ, "ARATU_SCRIPT": script}
    out = subprocess.run(command, cwd=ROOT, env=environment, capture_output=True, text=True, check=True)
    apk = out.stdout.strip().split("\n")[-1]
    adb("install", "--no-incremental", "-r", apk)
    return pathlib.Path(apk).stat().st_size / 2**20


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--reps", type=int, default=5)
    parser.add_argument("--seconds", type=float, default=10)
    parser.add_argument("--suite", choices=SUITES, default="mail")
    args = parser.parse_args()
    suite = SUITES[args.suite]
    example = suite["example"]
    views_size = install(["sh", "bench/android/bundle.sh"])
    for scenario, (script, activity, extras) in suite["scenarios"].items():
        package = f"dev.aratu.{example}"
        sizes = {
            "aratu": install(["cargo", "aratu", "build", "android", "--package", example, "--profile", "ship"], script),
            "views": views_size,
        }
        arms = {
            "aratu": (package, f"{package}/dev.aratu.AratuActivity", []),
            "views": (VIEWS, f"{VIEWS}/{activity}", extras),
        }
        samples = {name: [] for name in arms}
        with processors_at_full_speed():
            for arm in arms.values():
                sample(arm, 1)
            for rep in range(args.reps):
                for name in list(arms) if rep % 2 == 0 else list(reversed(arms)):
                    samples[name].append({**sample(arms[name], args.seconds), "apk": sizes[name]})
        print(f"\n### `{scenario}`, {args.seconds:.0f} s, {args.reps} interleaved repetitions\n")
        print("| Measure | " + " | ".join(samples) + " |")
        print("| --- |" + " ---: |" * len(samples))
        for title, key, form in ROWS:
            cells = []
            for rows in samples.values():
                values = [row[key] for row in rows]
                ends = [form.format(edge(values)) for edge in (statistics.median, min, max)]
                cells.append(f"{ends[0]} ({ends[1]} to {ends[2]})")
            print(f"| {title} | " + " | ".join(cells) + " |", flush=True)


if __name__ == "__main__":
    main()
