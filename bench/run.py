#!/usr/bin/env python3
"""Runs the same scenario in each arm and measures from outside: CPU, memory, startup and cadence."""

import argparse
import json
import os
import pathlib
import platform
import re
import signal
import statistics
import subprocess
import sys
import threading
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
RESULTS = ROOT / "bench" / "results"
RUN_TIMEOUT_S = 60

def rects(*extra):
    return lambda count, frames, churn: [
        str(ROOT / "target" / "release" / "rects"),
        "--auto", "--json", *extra,
        "--count", str(count), "--frames", str(frames), "--churn", str(churn),
    ]


def tiles(*extra):
    return lambda count, frames, churn: [
        str(ROOT / "target" / "release" / "tiles"),
        "--auto", "--json", *extra,
        "--count", str(count), "--frames", str(frames), "--churn", str(churn),
    ]


def native(name, *extra):
    return lambda count, frames, churn: [
        str(ROOT / "bench" / "build" / name), *extra,
        "--count", str(count), "--frames", str(frames), "--churn", str(churn),
    ]


def listing(*extra):
    return lambda count, frames, speed: [
        str(ROOT / "target" / "release" / "list"),
        "--auto", "--json", *extra,
        "--count", str(count), "--frames", str(frames), "--speed", str(speed),
    ]


def feed(*extra):
    return lambda count, frames, speed: [
        str(ROOT / "target" / "release" / "feed"),
        "--auto", "--json", *extra,
        "--count", str(count), "--frames", str(frames), "--speed", str(speed),
    ]


def article(*extra):
    return lambda count, frames, speed: [
        str(ROOT / "target" / "release" / "article"),
        "--auto", "--json", *extra,
        "--count", str(count), "--frames", str(frames), "--speed", str(speed),
    ]


def native_list(name, *extra):
    return lambda count, frames, speed: [
        str(ROOT / "bench" / "build" / name), *extra,
        "--count", str(count), "--frames", str(frames), "--speed", str(speed),
    ]


SUITES = {
    "rects": {
        "arms": {
            "aratu": rects(),
            "aratu-surface": rects("--backend", "surface"),
            "aratu-wgpu": rects("--backend", "wgpu"),
            "appkit-layers": native("appkit-layers"),
        },
        "scenarios": {"pan": 0, "churn": 1000},
        "counts": "1000,10000,100000",
    },
    "tiles": {
        "arms": {
            "aratu": tiles(),
            "aratu-surface": tiles("--backend", "surface"),
            "aratu-wgpu": tiles("--backend", "wgpu"),
            "appkit-tiles": native("appkit-tiles"),
        },
        "scenarios": {"flip": 8},
        "counts": "180,1800",
    },
    # Every tile turns and pulses each frame: one transform per element.
    "spin": {
        "arms": {
            "aratu": tiles("--spin"),
            "aratu-metal": tiles("--spin", "--backend", "metal"),
            "appkit-tiles": native("appkit-tiles", "--spin"),
        },
        "scenarios": {"spin": 0},
        "counts": "180,1800",
        "heading": "tiles, all turning",
    },
    # The scenario's value is the points scrolled per frame.
    "list": {
        "arms": {
            "aratu": listing(),
            "aratu-surface": listing("--backend", "surface"),
            "appkit-list": native_list("appkit-list"),
        },
        "scenarios": {"scroll": 12, "fling": 60},
        "counts": "1000,100000",
        "heading": "rows ({moving} points scrolled per frame)",
    },
    # The scenario's value is the points scrolled per frame.
    "feed": {
        "arms": {
            "aratu": feed(),
            "aratu-surface": feed("--backend", "surface"),
            "appkit-feed": native_list("appkit-feed"),
        },
        "scenarios": {"scroll": 12, "fling": 60},
        "counts": "1000,100000",
        "heading": "posts ({moving} points scrolled per frame)",
    },
    # The scenario's value is the points scrolled per frame.
    "article": {
        "arms": {
            "aratu": article(),
            "appkit-labels": native_list("appkit-article", "--labels"),
            "aratu-whole": article("--whole"),
            "appkit-text": native_list("appkit-article"),
        },
        "scenarios": {"scroll": 12, "fling": 60},
        "counts": "200,2000",
        "heading": "paragraphs ({moving} points scrolled per frame)",
    },
    # A character written on the first line each frame.
    "draft": {
        "arms": {
            "aratu": article("--edit"),
            "appkit-text": native_list("appkit-article", "--edit"),
        },
        "scenarios": {"write": 0},
        "counts": "20,200,2000",
        "heading": "paragraphs, a character a frame",
    },
}

HEADING = "elements ({moving} changing per frame)"
ARMS = SUITES["rects"]["arms"]
SCENARIOS = SUITES["rects"]["scenarios"]


def sh(*command):
    return subprocess.run(command, capture_output=True, text=True, check=False).stdout.strip()


def window_server_cpu_seconds():
    pid = sh("pgrep", "-x", "WindowServer").split("\n")[0]
    if not pid:
        return None
    parts = sh("ps", "-o", "cputime=", "-p", pid).split(":")
    if not parts or not parts[0]:
        return None
    seconds = 0.0
    for part in parts:
        seconds = seconds * 60 + float(part)
    return seconds


def parse_time_l(stderr):
    usage = {}
    first = re.search(r"([\d.]+) real\s+([\d.]+) user\s+([\d.]+) sys", stderr)
    if first:
        usage["real_s"], usage["user_s"], usage["sys_s"] = (float(first.group(i)) for i in (1, 2, 3))
    footprint = re.search(r"(\d+)\s+peak memory footprint", stderr)
    if footprint:
        usage["peak_footprint_mb"] = int(footprint.group(1)) / 1e6
    resident = re.search(r"(\d+)\s+maximum resident set size", stderr)
    if resident:
        usage["max_rss_mb"] = int(resident.group(1)) / 1e6
    return usage


def measure(command):
    """Runs a command that prints `first-frame` and one line of JSON, and measures the process from outside."""
    server_before = window_server_cpu_seconds()
    started = time.perf_counter()
    process = subprocess.Popen(
        ["/usr/bin/time", "-l", *command],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        start_new_session=True,
    )
    watchdog = threading.Timer(RUN_TIMEOUT_S, os.killpg, (process.pid, signal.SIGKILL))
    watchdog.start()
    result = {}
    for line in process.stdout:
        line = line.strip()
        if line == "first-frame":
            result["startup_ms"] = (time.perf_counter() - started) * 1e3
        elif line.startswith("{"):
            result.update(json.loads(line))
    stderr = process.stderr.read()
    _, status, usage = os.wait4(process.pid, 0)
    watchdog.cancel()
    server_after = window_server_cpu_seconds()

    result.update(parse_time_l(stderr))
    result["user_s"], result["sys_s"] = usage.ru_utime, usage.ru_stime
    result["cpu_s"] = usage.ru_utime + usage.ru_stime
    if server_before is not None and server_after is not None:
        result["window_server_cpu_s"] = server_after - server_before
    code = os.waitstatus_to_exitcode(status)
    if code != 0:
        result["error"] = "timeout" if code < 0 else f"exit {code}"
    return result


FASTEST_FPS = 0.0
ATTEMPTS = 3
# A run shorter than this is a warm-up: too few intervals to tell a frame rate.
SETTLED_FRAMES = 60


def steady(command):
    """Measures again a run that fell far below the frame rate already seen in this session.

    Catches the display dropping to 60 Hz or the window covered by another, without discarding a slow arm.
    """
    global FASTEST_FPS
    for attempt in range(1, ATTEMPTS + 1):
        result = measure(command)
        if result.get("frames", SETTLED_FRAMES) < SETTLED_FRAMES:
            break
        fps = result.get("fps", 0.0)
        FASTEST_FPS = max(FASTEST_FPS, fps)
        if result.get("error") != "timeout" and ("error" in result or fps >= 0.75 * FASTEST_FPS):
            break
    result["attempts"] = attempt
    return result


def run_once(arm, count, frames, churn):
    result = {"arm": arm, "count": count, "frames": frames, "churn": churn}
    result.update(steady(ARMS[arm](count, frames, churn)))
    return result


def build():
    packages = [part for name in ("rects", "tiles", "list", "feed", "article") for part in ("-p", name)]
    subprocess.run(["cargo", "build", "--release", *packages, "--features", "aratu-shell/wgpu"], cwd=ROOT, check=True)
    out = ROOT / "bench" / "build"
    out.mkdir(exist_ok=True)
    for source in sorted((ROOT / "bench" / "macos").glob("*/main.swift")):
        name = source.parent.name
        shared = [str(ROOT / "bench" / "article.swift")] if name.endswith("article") else []
        subprocess.run(["swiftc", "-O", "-o", str(out / name), str(source), *shared], check=True)


def conditions():
    return {
        "date": time.strftime("%Y-%m-%d %H:%M %z"),
        "machine": sh("sysctl", "-n", "machdep.cpu.brand_string"),
        "model": sh("sysctl", "-n", "hw.model"),
        "os": f"macOS {platform.mac_ver()[0]}",
        "power": sh("pmset", "-g", "batt").split("\n")[0].replace("Now drawing from ", "").strip("'"),
        "commit": sh("git", "-C", str(ROOT), "rev-parse", "--short", "HEAD"),
        "rustc": sh("rustc", "--version"),
        "swiftc": sh("swiftc", "--version").split("\n")[0],
    }


def median(runs, key):
    values = [run[key] for run in runs if key in run]
    return statistics.median(values) if values else None


def cell(value, pattern):
    return "—" if value is None else pattern.format(value)


def summarize(runs, frames):
    lines = []
    order = list(SCENARIOS)
    groups = sorted({(run["scenario"], run["count"]) for run in runs}, key=lambda g: (order.index(g[0]), g[1]))
    for scenario, count in groups:
        moving = "none" if SCENARIOS[scenario] == 0 else f"{SCENARIOS[scenario]:,}"
        count_text = f"{count:,}"
        lines.append(f"### `{scenario}`, {count_text} {HEADING.format(moving=moving)}\n")
        lines.append("| Measure | " + " | ".join(ARMS) + " |")
        lines.append("| --- | " + " | ".join("---:" for _ in ARMS) + " |")
        rows = [
            ("Time to first frame, ms", "startup_ms", "{:.0f}"),
            ("Frames per second", "fps", "{:.1f}"),
            ("Frame interval p99, ms", "interval_p99_us", None),
            ("Late frames", "late_frames", "{:.0f}"),
            ("Main-thread work p50, µs", "work_p50_us", "{:.0f}"),
            ("Main-thread work p99, µs", "work_p99_us", "{:.0f}"),
            ("Process CPU, s", "cpu_s", "{:.2f}"),
            ("WindowServer CPU, s", "window_server_cpu_s", "{:.2f}"),
            ("Peak memory, MB", "peak_footprint_mb", "{:.0f}"),
        ]
        for label, key, pattern in rows:
            cells = []
            for arm in ARMS:
                selected = [r for r in runs if (r["scenario"], r["count"], r["arm"]) == (scenario, count, arm)]
                value = median(selected, key)
                if key == "interval_p99_us":
                    cells.append(cell(None if value is None else value / 1e3, "{:.2f}"))
                else:
                    cells.append(cell(value, pattern))
            lines.append(f"| {label} | " + " | ".join(cells) + " |")
        lines.append("")
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--suite", choices=sorted(SUITES), default="rects")
    parser.add_argument("--frames", type=int, default=600)
    parser.add_argument("--counts")
    parser.add_argument("--scenarios")
    parser.add_argument("--reps", type=int, default=2)
    parser.add_argument("--arms")
    args = parser.parse_args()

    global ARMS, SCENARIOS, HEADING
    suite = SUITES[args.suite]
    ARMS, SCENARIOS = suite["arms"], suite["scenarios"]
    HEADING = suite.get("heading", HEADING)
    args.arms = args.arms or ",".join(ARMS)
    args.counts = args.counts or suite["counts"]
    args.scenarios = args.scenarios or ",".join(SCENARIOS)

    arms = [arm for arm in args.arms.split(",") if arm in ARMS]
    counts = [int(count) for count in args.counts.split(",")]
    scenarios = [name for name in args.scenarios.split(",") if name in SCENARIOS]

    build()
    for arm in arms:
        run_once(arm, counts[0], 2, 0)

    runs = []
    for scenario in scenarios:
        for count in counts:
            for rep in range(args.reps):
                order = arms if rep % 2 == 0 else list(reversed(arms))
                for arm in order:
                    run = run_once(arm, count, args.frames, SCENARIOS[scenario])
                    run.update({"scenario": scenario, "rep": rep})
                    runs.append(run)
                    status = run.get("error", f"{run.get('fps', 0):.1f} fps, cpu {run.get('cpu_s', 0):.2f} s")
                    print(f"{scenario:6} {count:>7} rep {rep} {arm:14} {status}", file=sys.stderr, flush=True)

    out = RESULTS / (time.strftime("%Y-%m-%d-%H%M") + "-" + args.suite)
    out.mkdir(parents=True, exist_ok=True)
    meta = conditions()
    (out / "runs.json").write_text(json.dumps({"conditions": meta, "runs": runs}, indent=1))
    meta["runs repeated after a disturbance"] = sum(run.get("attempts", 1) - 1 for run in runs)
    header = "\n".join(f"- **{key}:** {value}" for key, value in meta.items())
    summary = f"{header}\n- **frames per run:** {args.frames}\n- **repetitions:** {args.reps}, in forward and reverse order, after one warm-up run per arm; the table shows the median\n\n{summarize(runs, args.frames)}"
    (out / "summary.md").write_text(summary)
    print(summary)
    print(f"\nresults in {out.relative_to(ROOT)}", file=sys.stderr)


if __name__ == "__main__":
    main()
