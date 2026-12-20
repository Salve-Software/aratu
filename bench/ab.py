#!/usr/bin/env python3
"""Compara variantes do mesmo cenário, intercaladas, separando a CPU da abertura da CPU por frame.

Cada variante é `nome=comando`; o comando recebe `--frames N` no fim.

    python3 bench/ab.py antes="bench/build/tiles-before --auto --json" \\
                        depois="target/release/tiles --auto --json"
"""

import argparse
import shlex
import statistics
import sys

from run import ROOT, measure, steady

SHORT = 2

ROWS = [
    ("Abertura até o primeiro frame, ms", "startup_ms", "{:.0f}"),
    ("Intervalo entre frames p99, ms", "interval_p99_ms", "{:.2f}"),
    ("Frames atrasados", "late_frames", "{:.0f}"),
    ("Trabalho na thread principal p50, µs", "work_p50_us", "{:.0f}"),
    ("Trabalho na thread principal p99, µs", "work_p99_us", "{:.0f}"),
    ("CPU por frame em modo usuário, µs", "frame_user_us", "{:.0f}"),
    ("CPU por frame no kernel, µs", "frame_sys_us", "{:.0f}"),
    ("CPU por frame, µs", "frame_cpu_us", "{:.0f}"),
    ("CPU da abertura, ms", "start_cpu_ms", "{:.0f}"),
    ("Pico de memória, MB", "peak_footprint_mb", "{:.0f}"),
]


def sample(command, frames):
    short = measure([*command, "--frames", str(SHORT)])
    long = steady([*command, "--frames", str(frames + SHORT)])
    for run in (short, long):
        if "error" in run:
            return {"error": run["error"]}
    row = dict(long)
    row["interval_p99_ms"] = long.get("interval_p99_us", 0) / 1e3
    row["frame_user_us"] = (long["user_s"] - short["user_s"]) * 1e6 / frames
    row["frame_sys_us"] = (long["sys_s"] - short["sys_s"]) * 1e6 / frames
    row["frame_cpu_us"] = row["frame_user_us"] + row["frame_sys_us"]
    row["start_cpu_ms"] = short["cpu_s"] * 1e3
    return row


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("variants", nargs="+", metavar="nome=comando")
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
            status = row.get("error") or f"{row['frame_cpu_us']:.0f} µs de CPU por frame"
            print(f"rep {rep} {name:12} {status}", file=sys.stderr, flush=True)

    print(f"{args.frames} frames, {args.reps} repetições intercaladas; mediana (mínimo a máximo)\n")
    print("| Medida | " + " | ".join(variants) + " |")
    print("| --- |" + " ---: |" * len(variants))
    for label, key, form in ROWS:
        cells = []
        for name in variants:
            values = [row[key] for row in samples[name] if key in row]
            if not values:
                cells.append("—")
                continue
            middle, low, high = statistics.median(values), min(values), max(values)
            cells.append(f"{form.format(middle)} ({form.format(low)} a {form.format(high)})")
        print(f"| {label} | " + " | ".join(cells) + " |")


if __name__ == "__main__":
    main()
