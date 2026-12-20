# Aratu against AppKit on macOS: `rects` scenario

**Date:** 2026-12-19. **Raw data:** `bench/results/2026-12-19-2239/`.

A first signal, not a verdict. It is a Mac, not a phone; the build is `--release`, not `ship`; there
were only two repetitions, and the laptop was on battery.

## Conditions

- **date:** 2026-12-19 22:39 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** Battery Power
- **commit:** 458e82f
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **display:** 120 Hz, window of 1200 x 800 points (2400 x 1600 pixels)
- **run:** 600 frames, 2 repetitions in forward and reverse order; the tables show the median
- **command:** `python3 bench/run.py`

## What each arm does

The scenario is the same: a board of 20 x 20 quads with rounded corners, which moves as a whole
along a curve, and a larger quad that orbits on top. In `churn`, in addition, 1,000 quads change
position every frame.

- **aratu:** `examples/rects`, in `--auto` mode. Two layers, two draw calls.
- **appkit-layers:** `bench/macos/appkit-layers`. One `CALayer` per quad, with `cornerRadius` and a
  border, all children of a layer that is moved through `position`. `CADisplayLink` at 120 Hz,
  implicit animations turned off. This is how Core Animation composites any native screen.

## How it is measured

- **From outside, the same for both:** `/usr/bin/time -l` gives the process CPU (user + sys) and the
  peak memory; the WindowServer's `cputime` before and after gives the work that ended up in the
  compositor; startup runs from `exec` until the process prints `first-frame`.
- **From inside:** frame interval and main-thread work per frame. In AppKit, the work runs from the
  start of the callback until the run loop goes idle, which includes the Core Animation commit.
- **Late frame:** an interval greater than 1.5 times the median.

## Results

### `pan`, 1,000 quads (none moving per frame)

| Measure | aratu | appkit-layers |
| --- | ---: | ---: |
| Time to first frame, ms | 550 | 282 |
| Frames per second | 118.6 | 119.9 |
| Frame interval p99, ms | 9.20 | 8.36 |
| Late frames | 2 | 0 |
| Main-thread work p50, µs | 388 | 304 |
| Main-thread work p99, µs | 636 | 463 |
| Process CPU, s | 0.93 | 0.34 |
| WindowServer CPU, s | 2.45 | 2.38 |
| Peak memory, MB | 178 | 17 |

### `pan`, 10,000 quads (none moving per frame)

| Measure | aratu | appkit-layers |
| --- | ---: | ---: |
| Time to first frame, ms | 126 | 152 |
| Frames per second | 119.6 | 119.7 |
| Frame interval p99, ms | 9.04 | 8.36 |
| Late frames | 2 | 2 |
| Main-thread work p50, µs | 378 | 1932 |
| Main-thread work p99, µs | 614 | 2504 |
| Process CPU, s | 0.82 | 1.29 |
| WindowServer CPU, s | 2.29 | 3.40 |
| Peak memory, MB | 175 | 26 |

### `pan`, 100,000 quads (none moving per frame)

| Measure | aratu | appkit-layers |
| --- | ---: | ---: |
| Time to first frame, ms | 157 | 609 |
| Frames per second | 119.5 | 116.2 |
| Frame interval p99, ms | 8.98 | 12.07 |
| Late frames | 1 | 6 |
| Main-thread work p50, µs | 394 | 6701 |
| Main-thread work p99, µs | 606 | 8591 |
| Process CPU, s | 0.86 | 4.92 |
| WindowServer CPU, s | 2.38 | 7.18 |
| Peak memory, MB | 184 | 148 |

### `churn`, 1,000 quads (1,000 moving per frame)

| Measure | aratu | appkit-layers |
| --- | ---: | ---: |
| Time to first frame, ms | 136 | 130 |
| Frames per second | 119.7 | 119.9 |
| Frame interval p99, ms | 9.02 | 8.36 |
| Late frames | 1 | 0 |
| Main-thread work p50, µs | 432 | 999 |
| Main-thread work p99, µs | 694 | 1191 |
| Process CPU, s | 0.89 | 0.64 |
| WindowServer CPU, s | 2.33 | 2.62 |
| Peak memory, MB | 172 | 17 |

### `churn`, 10,000 quads (1,000 moving per frame)

| Measure | aratu | appkit-layers |
| --- | ---: | ---: |
| Time to first frame, ms | 145 | 156 |
| Frames per second | 119.5 | 119.0 |
| Frame interval p99, ms | 9.02 | 8.50 |
| Late frames | 2 | 3 |
| Main-thread work p50, µs | 468 | 2524 |
| Main-thread work p99, µs | 753 | 3110 |
| Process CPU, s | 0.90 | 1.60 |
| WindowServer CPU, s | 2.35 | 3.97 |
| Peak memory, MB | 176 | 27 |

### `churn`, 100,000 quads (1,000 moving per frame)

| Measure | aratu | appkit-layers |
| --- | ---: | ---: |
| Time to first frame, ms | 155 | 605 |
| Frames per second | 119.4 | 107.1 |
| Frame interval p99, ms | 8.99 | 20.88 |
| Late frames | 2 | 67 |
| Main-thread work p50, µs | 493 | 7557 |
| Main-thread work p99, µs | 786 | 19801 |
| Process CPU, s | 0.96 | 6.21 |
| WindowServer CPU, s | 2.32 | 9.08 |
| Peak memory, MB | 181 | 148 |

## Reading

**Where Aratu wins: scale.** Its work per frame does not depend on the size of the scene.

| 100,000 quads, `churn` | aratu   | appkit-layers |
| ---------------------- | ------: | ------------: |
| Main-thread work p50   | 0.49 ms | 7.56 ms       |
| Process CPU            | 0.96 s  | 6.21 s        |
| WindowServer CPU       | 2.32 s  | 9.08 s        |
| Late frames            | 2       | 67            |
| Startup                | 155 ms  | 605 ms        |

With 10,000 quads the advantage already shows: 0.38 ms versus 1.93 ms on the main thread.

**Where Aratu loses: a screen of real size.** With 1,000 quads, which is what an app screen has,
native wins on three measures.

| 1,000 quads, `pan` | aratu   | appkit-layers |
| ------------------ | ------: | ------------: |
| Process CPU        | 0.93 s  | 0.34 s        |
| Peak memory        | 178 MB  | 17 MB         |
| Frame interval p99 | 9.20 ms | 8.36 ms       |

**Tie:** startup on a small scene (130 to 150 ms in both) and WindowServer CPU with 1,000 quads.

## Why we lose

**Memory.** The process's `footprint` with 1,000 quads adds up to 162 MB: 89 MB of GPU memory that
depends on neither the scene nor the window, 45 MB from the three 2400 x 1600 drawables, and 12 MB
of malloc. The 89 MB appear at the first `write_buffer` followed by `submit`, in 2 MB blocks. In a
pure Metal process, the same pattern only appears when the destination of a copy is a buffer with
`storageModePrivate`: 40 MB with private, nothing with shared, and the whole process stays at 5 MB.
wgpu creates every buffer that is not mappable as private, and the `MAPPABLE_PRIMARY_BUFFERS`
feature did not change the result.

**CPU.** The frame does almost nothing and costs 0.4 ms on the main thread, plus the work of wgpu's
helper threads: about 0.9 s of CPU per 600 frames. AppKit, to move a layer, does almost no work in
the process.

**Frame pacing.** Aratu's loop requests the next frame with `request_redraw` and blocks in
`get_current_texture`. AppKit is called by a display link. Our p99 ends up 0.6 ms higher.

## What to do

A direct Metal backend in place of wgpu on Apple platforms, with shared buffers written without an
intermediate copy, two drawables instead of three, and a loop driven by the display link. The goal
is to beat `appkit-layers` with 1,000 quads as well, on the three measures above. Recorded as
ADR-0005.

## Limits of this measurement

- WindowServer CPU includes everything that was on screen, not just the arm. It is useful for
  comparing the arms with each other, not as an absolute value.
- The Core Animation arm does not see a frame dropped inside the render server; its number of late
  frames is a floor.
- The first run after recompiling started up in 550 ms (aratu) and 282 ms (appkit), versus 130 to
  150 ms in the following ones. With two repetitions, that pulls the startup median of `pan` with
  1,000 quads upward.
- The SwiftUI arm is missing, and so is a measurement on a device.
