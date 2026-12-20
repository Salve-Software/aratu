#!/usr/bin/env python3
"""How much each way of putting a frame on screen on macOS costs, in process CPU."""

import argparse
import os
import pathlib
import statistics
import subprocess

ROOT = pathlib.Path(__file__).resolve().parent.parent
BINARY = ROOT / "bench" / "build" / "present-floor"
MODES = {
    "idle": "nothing, only receives the display link",
    "layer": "changes the color of one CALayer",
    "layers": "changes the color of nine CALayers",
    "retained": "180 CALayers: changes the color of nine and rewrites a 250 x 40 label",
    "glyphs": "180 CALayers: changes the color of nine and the crop of three glyphs in an atlas",
    "cpu": "writes 44 x 44 pixels into a surface and sets it as contents",
    "offscreen": "one Metal render pass into a surface, without presenting",
    "unretained": "the same, with an unretained command buffer",
    "surface-nowait": "render pass and contents, without waiting for the GPU",
    "surface-async": "render pass, and contents when the GPU schedules it",
    "surface": "render pass, waits for the GPU to schedule it, contents",
    "metal": "render pass presented by CAMetalLayer",
    "metal-link": "the same, driven by CAMetalDisplayLink",
}
FRAMES = 600
REPS = 3


def cpu(mode, frames):
    process = subprocess.Popen([str(BINARY), mode, str(frames)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    _, _, usage = os.wait4(process.pid, 0)
    return usage.ru_utime, usage.ru_stime


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("modes", nargs="*", default=list(MODES))
    args = parser.parse_args()

    source = ROOT / "bench" / "macos" / "present-floor" / "main.swift"
    BINARY.parent.mkdir(exist_ok=True)
    subprocess.run(["swiftc", "-O", "-o", str(BINARY), str(source)], check=True)

    samples = {mode: [] for mode in args.modes}
    for mode in args.modes:
        cpu(mode, 2)
    for rep in range(REPS):
        for mode in args.modes if rep % 2 == 0 else reversed(args.modes):
            start_user, start_system = cpu(mode, 2)
            run_user, run_system = cpu(mode, FRAMES + 2)
            samples[mode].append(((run_user - start_user) * 1e6 / FRAMES, (run_system - start_system) * 1e6 / FRAMES))

    print("| What the program does per frame | user | kernel | total |")
    print("| --- | ---: | ---: | ---: |")
    for mode in args.modes:
        user = statistics.median(sample[0] for sample in samples[mode])
        system = statistics.median(sample[1] for sample in samples[mode])
        print(f"| {MODES[mode]} | {user:.0f} µs | {system:.0f} µs | {user + system:.0f} µs |")


if __name__ == "__main__":
    main()
