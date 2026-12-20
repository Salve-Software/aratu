#!/usr/bin/env python3
"""Compares variants of the same scenario, interleaved, separating startup CPU from per-frame CPU.

Each variant is `name=command`; the command receives `--frames N` at the end.

    python3 bench/ab.py before="bench/build/tiles-before --auto --json" \\
                        after="target/release/tiles --auto --json"
"""

import argparse
import shlex
import statistics
import sys

from run import ATTEMPTS, ROOT, measure, steady

SHORT = 2

ROWS = [
    ("Time to first frame, ms", "startup_ms", "{:.0f}"),
    ("Frame interval p99, ms", "interval_p99_ms", "{:.2f}"),
    ("Late frames", "late_frames", "{:.0f}"),
    ("Main-thread work p50, µs", "work_p50_us", "{:.0f}"),
    ("Main-thread work p99, µs", "work_p99_us", "{:.0f}"),
    ("CPU per frame, user, µs", "frame_user_us", "{:.0f}"),
    ("CPU per frame, kernel, µs", "frame_sys_us", "{:.0f}"),
    ("CPU per frame, µs", "frame_cpu_us", "{:.0f}"),
    ("Startup CPU, ms", "start_cpu_ms", "{:.0f}"),
    ("Peak memory, MB", "peak_footprint_mb", "{:.0f}"),
]


def sample(command, frames):
    for _ in range(ATTEMPTS):
        short = measure([*command, "--frames", str(SHORT)])
        long = steady([*command, "--frames", str(frames + SHORT)])
        for run in (short, long):
            if "error" in run:
                return {"error": run["error"]}
        user = long["user_s"] - short["user_s"]
        kernel = long["sys_s"] - short["sys_s"]
        if user < 0 or kernel < 0:
            print("retrying a pair with a negative CPU delta", file=sys.stderr, flush=True)
            continue
        row = dict(long)
        row["interval_p99_ms"] = long.get("interval_p99_us", 0) / 1e3
        row["frame_user_us"] = user * 1e6 / frames
        row["frame_sys_us"] = kernel * 1e6 / frames
        row["frame_cpu_us"] = row["frame_user_us"] + row["frame_sys_us"]
        row["start_cpu_ms"] = short["cpu_s"] * 1e3
        return row
    return {"error": "negative CPU delta after repeated startup measurements"}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("variants", nargs="+", metavar="name=command")
    parser.add_argument("--frames", type=int, default=600)
    parser.add_argument("--reps", type=int, default=5)
    args = parser.parse_args()

    variants = {}
    for spec in args.variants:
        name, _, command = spec.partition("=")
        variants[name] = [str(ROOT / part) if (ROOT / part).is_file() else part for part in shlex.split(command)]

    for command in variants.values():
        measure([*command, "--frames", str(SHORT)])

    samples = {name: [] for name in variants}
    for rep in range(args.reps):
        order = list(variants) if rep % 2 == 0 else list(reversed(variants))
        for name in order:
            row = sample(variants[name], args.frames)
            samples[name].append(row)
            status = row.get("error") or f"{row['frame_cpu_us']:.0f} µs of CPU per frame"
            print(f"rep {rep} {name:12} {status}", file=sys.stderr, flush=True)

    print(f"{args.frames} frames, {args.reps} interleaved repetitions; median (minimum to maximum)\n")
    for name, rows in samples.items():
        failures = sum("error" in row for row in rows)
        if failures:
            print(f"{name}: {failures} failed repetitions out of {args.reps}\n")
    print("| Measure | " + " | ".join(variants) + " |")
    print("| --- |" + " ---: |" * len(variants))
    for label, key, form in ROWS:
        cells = []
        for name in variants:
            values = [row[key] for row in samples[name] if key in row]
            if not values:
                cells.append("—")
                continue
            middle, low, high = statistics.median(values), min(values), max(values)
            cells.append(f"{form.format(middle)} ({form.format(low)} to {form.format(high)})")
        print(f"| {label} | " + " | ".join(cells) + " |")


if __name__ == "__main__":
    main()
