#!/usr/bin/env python3
"""Quanto custa, em CPU do processo, cada jeito de pôr um frame na tela no macOS."""

import pathlib
import re
import subprocess

ROOT = pathlib.Path(__file__).resolve().parent.parent
BINARY = ROOT / "bench" / "build" / "present-floor"
MODES = {
    "idle": "nada, só recebe o display link",
    "layer": "troca a cor de uma CALayer",
    "offscreen": "um render pass Metal numa textura, sem apresentar",
    "surface": "o mesmo, e a textura vira contents de uma camada",
    "metal": "o mesmo, apresentado por CAMetalLayer",
}
FRAMES = 600


def cpu(mode, frames):
    report = subprocess.run(
        ["/usr/bin/time", "-l", str(BINARY), mode, str(frames)],
        capture_output=True, text=True, check=True,
    ).stderr
    user, system = re.search(r"([\d.]+) user\s+([\d.]+) sys", report).groups()
    return float(user), float(system)


def main():
    source = ROOT / "bench" / "macos" / "present-floor" / "main.swift"
    BINARY.parent.mkdir(exist_ok=True)
    subprocess.run(["swiftc", "-O", "-o", str(BINARY), str(source)], check=True)

    print("| O que o programa faz por frame | usuário | kernel | total |")
    print("| --- | ---: | ---: | ---: |")
    for mode, label in MODES.items():
        cpu(mode, 2)
        start_user, start_system = min(cpu(mode, 2) for _ in range(2))
        run_user, run_system = min(cpu(mode, FRAMES + 2) for _ in range(2))
        user = (run_user - start_user) * 1e6 / FRAMES
        system = (run_system - start_system) * 1e6 / FRAMES
        print(f"| {label} | {user:.0f} µs | {system:.0f} µs | {user + system:.0f} µs |")


if __name__ == "__main__":
    main()
