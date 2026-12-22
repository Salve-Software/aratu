#!/usr/bin/env python3
"""Compares the CPU and the memory of variants that run without input, over the same time.

Each variant is `name=command`; the command must not stop by itself.

    python3 bench/coast.py tracks="target/release/feed --auto --fling 6000" \\
                           frames="target/release/feed --auto --fling 6000 --watch"
"""

import argparse
import re
import shlex
import statistics
import subprocess
import time

from run import ROOT

ROWS = [
    ("Process CPU, ms a second", "cpu", "{:.1f}"),
    ("Peak memory, MB", "peak", "{:.0f}"),
]


def cpu_ms(pid):
    out = subprocess.run(["ps", "-o", "time=", "-p", str(pid)], capture_output=True, text=True)
    minutes, seconds = out.stdout.strip().split(":")
    return (int(minutes) * 60 + float(seconds)) * 1e3


def peak_mb(pid):
    out = subprocess.run(["footprint", "-p", str(pid)], capture_output=True, text=True).stdout
    size, unit = re.search(r"phys_footprint_peak: ([\d.]+) (\w+)", out).groups()
    return float(size) * {"KB": 1 / 1024, "MB": 1, "GB": 1024}[unit]


def sample(command, seconds):
    process = subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        time.sleep(1.5)
        before, start = cpu_ms(process.pid), time.monotonic()
        time.sleep(seconds)
        spent, passed = cpu_ms(process.pid) - before, time.monotonic() - start
        return {"cpu": spent / passed, "peak": peak_mb(process.pid)}
    finally:
        process.terminate()
        process.wait()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("variants", nargs="+", metavar="name=command")
    parser.add_argument("--seconds", type=float, default=8)
    parser.add_argument("--reps", type=int, default=3)
    args = parser.parse_args()

    variants = {}
    for spec in args.variants:
        name, _, command = spec.partition("=")
        parts = shlex.split(command)
        variants[name] = [str(ROOT / part) if (ROOT / part).is_file() else part for part in parts]

    samples = {name: [] for name in variants}
    for rep in range(args.reps):
        for name in list(variants) if rep % 2 == 0 else list(reversed(variants)):
            samples[name].append(sample(variants[name], args.seconds))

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
