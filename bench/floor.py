#!/usr/bin/env python3
"""Quanto custa, em CPU do processo, cada jeito de pôr um frame na tela no macOS."""

import argparse
import os
import pathlib
import statistics
import subprocess

ROOT = pathlib.Path(__file__).resolve().parent.parent
BINARY = ROOT / "bench" / "build" / "present-floor"
MODES = {
    "idle": "nada, só recebe o display link",
    "layer": "troca a cor de uma CALayer",
    "layers": "troca a cor de nove CALayers",
    "retained": "180 CALayers: troca a cor de nove e reescreve um rótulo de 250 x 40",
    "glyphs": "180 CALayers: troca a cor de nove e o recorte de três glifos num atlas",
    "cpu": "escreve 44 x 44 pixels numa superfície e a põe como contents",
    "offscreen": "um render pass Metal numa superfície, sem apresentar",
    "unretained": "o mesmo, com command buffer sem retenção",
    "surface-nowait": "render pass e contents, sem esperar a GPU",
    "surface-async": "render pass, e contents quando a GPU agenda",
    "surface": "render pass, espera a GPU agendar, contents",
    "metal": "render pass apresentado por CAMetalLayer",
    "metal-link": "o mesmo, dirigido por CAMetalDisplayLink",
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

    print("| O que o programa faz por frame | usuário | kernel | total |")
    print("| --- | ---: | ---: | ---: |")
    for mode in args.modes:
        user = statistics.median(sample[0] for sample in samples[mode])
        system = statistics.median(sample[1] for sample in samples[mode])
        print(f"| {MODES[mode]} | {user:.0f} µs | {system:.0f} µs | {user + system:.0f} µs |")


if __name__ == "__main__":
    main()
