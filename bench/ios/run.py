#!/usr/bin/env python3
"""Runs the same inbox in Aratu, UIKit and SwiftUI on the booted simulator and compares processes.

A simulator's apps are processes of the Mac, so their CPU and memory can be read from outside. Each
app follows a script of its own: nothing touches the screen, as what drives a test reads the
accessibility tree inside the app and costs more than the app does. While such a driver is on, every
app that opens takes two seconds and 35 MB more.

    python3 bench/ios/run.py --reps 3 --seconds 10
"""

import argparse
import pathlib
import re
import statistics
import subprocess
import sys
import threading
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
ARMS = {
    "aratu": ("dev.aratu.mail", "Mail.app/mail"),
    "uikit": ("dev.aratu.bench.uikit-mail", "uikit-mail.app/uikit-mail"),
    "swiftui": ("dev.aratu.bench.swiftui-mail", "swiftui-mail.app/swiftui-mail"),
}
SCENARIOS = {
    "fling": {
        "aratu": ["--auto", "--fling", "3000"],
        "uikit": ["--fling", "3000"],
        "swiftui": ["--fling", "3000"],
    },
    "pages": {
        "aratu": ["--auto"],
        "uikit": ["--pages", "700"],
        "swiftui": ["--pages", "700"],
    },
}
ROWS = [
    ("Launch to first frame, ms", "launch", "{:.0f}"),
    ("CPU to launch, ms", "started", "{:.0f}"),
    ("Process CPU, ms a second", "cpu", "{:.1f}"),
    ("Compositor CPU, ms a second", "compositor", "{:.0f}"),
    ("Peak memory, MB", "peak", "{:.0f}"),
]


def simctl(*args):
    return subprocess.run(["xcrun", "simctl", *args], capture_output=True, text=True)


def pid_of(pattern):
    found = subprocess.run(["pgrep", "-f", pattern], capture_output=True, text=True).stdout.split()
    return found[0] if found else None


def cpu_ms(pid):
    out = subprocess.run(["ps", "-o", "time=", "-p", pid], capture_output=True, text=True).stdout
    parts = re.split(r"[:-]", out.strip())
    return sum(float(part) * 60**at for at, part in enumerate(reversed(parts))) * 1e3


def peak_mb(pid):
    out = subprocess.run(["footprint", "-p", pid], capture_output=True, text=True).stdout
    size, unit = re.search(r"phys_footprint_peak: ([\d.]+) (\w+)", out).groups()
    return float(size) * {"KB": 1 / 1024, "MB": 1, "GB": 1024}[unit]


def sample(arm, scenario, seconds):
    bundle, pattern = ARMS[arm]
    simctl("terminate", "booted", bundle)
    time.sleep(0.8)
    began = time.monotonic()
    command = ["xcrun", "simctl", "launch", "--console-pty", "booted", bundle]
    app = subprocess.Popen(
        [*command, *SCENARIOS[scenario][arm]],
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    row = {}
    for line in app.stdout:
        if "first-frame" in line:
            row["launch"] = (time.monotonic() - began) * 1e3
            break
    threading.Thread(target=lambda: [None for _ in app.stdout], daemon=True).start()
    pid, compositor = pid_of(pattern), pid_of("SimRenderServer|backboardd")
    time.sleep(0.4)
    row["started"] = cpu_ms(pid)
    time.sleep(1.0)
    before, start = (cpu_ms(pid), cpu_ms(compositor)), time.monotonic()
    time.sleep(seconds)
    after, passed = (cpu_ms(pid), cpu_ms(compositor)), time.monotonic() - start
    row["cpu"], row["compositor"] = ((b - a) / passed for a, b in zip(before, after))
    row["peak"] = peak_mb(pid)
    simctl("terminate", "booted", bundle)
    app.wait()
    return row


def is_automated():
    """Whether a test driver left accessibility on, which each app then loads and serves."""
    domain = ["defaults", "read", "com.apple.Accessibility", "AutomationEnabled"]
    return simctl("spawn", "booted", *domain).stdout.strip() == "1"


def install():
    build = [["sh", "examples/mail/ios/bundle.sh"]]
    build += [["sh", "bench/ios/bundle.sh", name] for name in ("uikit-mail", "swiftui-mail")]
    for command in build:
        out = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, check=True).stdout
        simctl("install", "booted", out.strip().split("\n")[-1])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--reps", type=int, default=3)
    parser.add_argument("--seconds", type=float, default=10)
    parser.add_argument("--scenarios", nargs="+", default=list(SCENARIOS), choices=SCENARIOS)
    args = parser.parse_args()
    if is_automated():
        sys.exit("a test driver is on: end it and turn off AutomationEnabled in com.apple.Accessibility")
    install()
    for arm in ARMS:
        sample(arm, "pages", 1)
    for scenario in args.scenarios:
        samples = {arm: [] for arm in ARMS}
        for rep in range(args.reps):
            for arm in list(ARMS) if rep % 2 == 0 else list(reversed(ARMS)):
                samples[arm].append(sample(arm, scenario, args.seconds))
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
