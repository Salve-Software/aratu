# Layers for calm scenes, Metal for busy ones, on macOS

**Date:** 2026-12-20. **Raw data:** `bench/results/2026-12-20-1324-tiles/`,
`2026-12-20-1327-rects/` (`pan`) and `2026-12-20-1331-rects/` (`churn`).

`2026-12-20-macos-surface.md` ended with Aratu still behind AppKit on process CPU in the two small
scenes where almost nothing changes, because every frame sent a render pass to the GPU. This
report measures the way out that was built (ADR-0009): show a small, calm scene as Core Animation
layers, which the system compositor draws, and keep Metal for scenes that are large or busy.

A signal, not a verdict: one Mac, no phone yet.

## Conditions

- **date:** 2026-12-20 13:24 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **display:** 120 Hz; a 432 x 900 point window in `tiles`, 1200 x 800 in `rects`
- **commands:** `python3 bench/floor.py`, `python3 bench/ab.py ...`,
  `python3 bench/run.py --suite tiles --reps 3`, `--suite rects --scenarios pan --reps 3` and
  `--suite rects --scenarios churn --reps 3`

## The floor of a retained layer tree

Minimal Swift program (`bench/macos/present-floor`), process CPU per frame, median of 3
interleaved runs. Neither of the first three creates a Metal device.

| What the program does per frame | user | kernel | total |
| --- | ---: | ---: | ---: |
| nothing, it only receives the display link | 102 µs | 38 µs | 140 µs |
| changes the color of nine CALayers | 230 µs | 70 µs | 300 µs |
| 180 CALayers: nine colors and the crop of three glyphs in an atlas | 305 µs | 71 µs | 376 µs |
| 180 CALayers: nine colors and a 250 x 40 label rewritten as a surface | 334 µs | 117 µs | 451 µs |

In the same session the AppKit arm of `tiles` cost 488 µs per frame; a render pass shown as layer
contents had measured 531 µs a few minutes earlier. A label as one layer per glyph, cut from a shared atlas, is 75 µs cheaper
than a label rewritten as a bitmap, and peak memory is 17 MB either way.

## Each choice, measured in Aratu

Median of interleaved runs of 600 frames (`bench/ab.py`); minimum to maximum in parentheses.

**Layers against the surface backend and AppKit, `tiles` with 180 tiles, 5 runs**

| Measure | layers | surface | appkit-tiles |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 94 | 94 | 113 |
| Frame interval p99, ms | 8.51 | 8.46 | 8.40 |
| Main-thread work p50, µs | 210 | 220 | 396 |
| Main-thread work p99, µs | 569 | 390 | 740 |
| CPU per frame, user, µs | 319 | 412 | 396 |
| CPU per frame, kernel, µs | 77 | 241 | 72 |
| CPU per frame, µs | 395 (346 to 470) | 654 (531 to 705) | 468 (341 to 493) |
| Peak memory, MB | 27 | 96 | 17 |

**Where each path wins, CPU per frame, 3 runs**

| Scenario | layers | surface | native |
| --- | ---: | ---: | ---: |
| `rects`, 1,000 quads panning | 298 µs | 723 µs | 421 µs |
| `rects`, 1,000 quads moving per frame | 863 µs | 609 µs | 808 µs |

Panning is one property of one container layer. Moving every quad is a thousand property changes,
where a single render pass is cheaper: that is the case for switching.

**Nodes in groups**

The compositor's commit grows with the number of siblings of whatever changed, as AppKit's own
numbers show between 180 and 1,800 layers. Putting the nodes in groups keeps that list short.
`tiles`, CPU per frame, 4 runs:

| Tree | 1,800 tiles | 180 tiles |
| --- | ---: | ---: |
| flat | 773 µs | |
| groups of 64 | 625 µs | |
| groups of 64, second session | 584 µs | 495 µs |
| groups of 16, second session | 523 µs | 423 µs |
| groups of 16, third session | 617 µs | 516 µs |
| groups of 8, third session | 621 µs | 503 µs |
| groups of 4, third session | 655 µs | 527 µs |

Sessions are not comparable with each other; within one, 16 beats 64 and nothing beats 16.

**Switching.** `rects` with 1,000 quads, 150 busy frames and then calm: memory footprint 87 MB
during the burst on Metal, 34 MB at 5 s into the run and 18 MB at 8 s, once the idle Metal backend
is freed.

## The suites, with the adaptive backend as the macOS default

`aratu` chooses per scene; `aratu-surface` is the same binary forced onto Metal with
`--backend surface`. Three repetitions; no run had to be repeated.

### `flip`, 180 elements (8 changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 100 | 106 | 152 | 122 |
| Frames per second | 119.6 | 119.0 | 119.0 | 119.8 |
| Frame interval p99, ms | 8.45 | 8.44 | 9.00 | 8.36 |
| Late frames | 1 | 2 | 2 | 1 |
| Main-thread work p50, µs | 312 | 235 | 554 | 404 |
| Main-thread work p99, µs | 551 | 384 | 800 | 735 |
| Process CPU, s | 0.36 | 0.52 | 1.07 | 0.38 |
| WindowServer CPU, s | 2.43 | 2.52 | 2.37 | 2.47 |
| Peak memory, MB | 27 | 96 | 142 | 17 |

### `flip`, 1,800 elements (8 changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 105 | 105 | 167 | 122 |
| Frames per second | 119.0 | 119.2 | 119.4 | 119.9 |
| Frame interval p99, ms | 8.45 | 8.47 | 8.82 | 8.37 |
| Late frames | 1 | 1 | 1 | 1 |
| Main-thread work p50, µs | 387 | 285 | 670 | 592 |
| Main-thread work p99, µs | 805 | 466 | 968 | 1292 |
| Process CPU, s | 0.43 | 0.55 | 1.12 | 0.52 |
| WindowServer CPU, s | 2.28 | 2.52 | 2.36 | 2.36 |
| Peak memory, MB | 32 | 104 | 145 | 18 |

### `pan`, 1,000 elements (none changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 101 | 114 | 150 | 123 |
| Frames per second | 119.5 | 119.3 | 119.2 | 119.8 |
| Frame interval p99, ms | 8.44 | 8.45 | 8.85 | 8.36 |
| Late frames | 1 | 1 | 2 | 2 |
| Main-thread work p50, µs | 91 | 125 | 427 | 271 |
| Main-thread work p99, µs | 184 | 207 | 593 | 498 |
| Process CPU, s | 0.24 | 0.48 | 0.95 | 0.34 |
| WindowServer CPU, s | 1.94 | 2.41 | 2.43 | 2.21 |
| Peak memory, MB | 19 | 124 | 170 | 17 |

### `pan`, 10,000 elements (none changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 96 | 98 | 154 | 156 |
| Frames per second | 119.0 | 119.0 | 119.0 | 119.9 |
| Frame interval p99, ms | 8.44 | 8.45 | 8.81 | 8.41 |
| Late frames | 1 | 2 | 3 | 1 |
| Main-thread work p50, µs | 130 | 125 | 427 | 1874 |
| Main-thread work p99, µs | 238 | 242 | 569 | 2406 |
| Process CPU, s | 0.46 | 0.45 | 0.98 | 1.28 |
| WindowServer CPU, s | 2.33 | 2.29 | 2.42 | 3.13 |
| Peak memory, MB | 127 | 125 | 174 | 27 |

### `pan`, 100,000 elements (none changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 145 | 121 | 148 | 713 |
| Frames per second | 119.1 | 119.1 | 119.2 | 109.0 |
| Frame interval p99, ms | 8.51 | 8.44 | 9.10 | 11.77 |
| Late frames | 1 | 1 | 2 | 6 |
| Main-thread work p50, µs | 158 | 156 | 449 | 6610 |
| Main-thread work p99, µs | 236 | 224 | 633 | 8507 |
| Process CPU, s | 0.55 | 0.55 | 1.04 | 4.79 |
| WindowServer CPU, s | 2.37 | 2.38 | 2.43 | 7.20 |
| Peak memory, MB | 134 | 135 | 182 | 148 |

### `churn`, 1,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 122 | 115 | 141 | 135 |
| Frames per second | 119.2 | 118.8 | 119.4 | 119.9 |
| Frame interval p99, ms | 8.47 | 8.47 | 8.46 | 8.36 |
| Late frames | 2 | 2 | 1 | 0 |
| Main-thread work p50, µs | 164 | 167 | 475 | 740 |
| Main-thread work p99, µs | 258 | 259 | 655 | 1203 |
| Process CPU, s | 0.53 | 0.52 | 1.00 | 0.63 |
| WindowServer CPU, s | 2.38 | 2.37 | 2.54 | 2.58 |
| Peak memory, MB | 132 | 131 | 170 | 17 |

### `churn`, 10,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 113 | 117 | 150 | 179 |
| Frames per second | 119.0 | 118.8 | 119.1 | 119.7 |
| Frame interval p99, ms | 8.47 | 8.48 | 9.13 | 8.37 |
| Late frames | 1 | 2 | 1 | 1 |
| Main-thread work p50, µs | 163 | 166 | 550 | 2589 |
| Main-thread work p99, µs | 250 | 262 | 747 | 3083 |
| Process CPU, s | 0.53 | 0.54 | 1.08 | 1.61 |
| WindowServer CPU, s | 2.40 | 2.37 | 2.46 | 3.48 |
| Peak memory, MB | 128 | 125 | 171 | 27 |

### `churn`, 100,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 126 | 122 | 174 | 728 |
| Frames per second | 118.8 | 118.9 | 118.8 | 106.9 |
| Frame interval p99, ms | 8.49 | 8.45 | 8.93 | 24.98 |
| Late frames | 2 | 1 | 2 | 49 |
| Main-thread work p50, µs | 166 | 160 | 564 | 7160 |
| Main-thread work p99, µs | 254 | 258 | 749 | 20798 |
| Process CPU, s | 0.55 | 0.53 | 1.11 | 4.98 |
| WindowServer CPU, s | 2.36 | 2.40 | 2.50 | 7.58 |
| Peak memory, MB | 141 | 135 | 180 | 148 |

## Reading

**Against AppKit.** Aratu is ahead on process CPU, main-thread work and time to first frame in all
eight cases. Process CPU goes from 0.36 against 0.38 s in the smallest case to 0.55 against 4.98 s
in the largest. The two cases lost in the previous report are now won: `tiles` with 180 tiles and
`rects` with 1,000 quads panning (0.24 against 0.34 s).

**Where it still loses.** Peak memory in six of the eight cases: 19 to 32 MB against 17 to 18 MB
while on layers, and 127 to 132 MB against 17 to 27 MB once Metal is in use; it wins with 100,000
quads. Frame interval p99 is 0.03 to 0.11 ms behind in every case but the two with 100,000 quads.

**Against forcing Metal.** On the scenes that stay on layers, process CPU drops from 0.48-0.55 s
to 0.24-0.43 s and memory from 96-124 MB to 19-32 MB. Main-thread work goes up in `tiles`, from
235 to 312 µs and from 285 to 387 µs, because the compositor's commit runs on the main thread.
On the scenes that go to Metal the two columns are the same within noise.

## After this report

The tinted copies of the atlas were sized by the rows the atlas has in use instead of by the whole
atlas. `tiles` rerun the same way (`bench/results/2026-12-20-1337-tiles/`): peak memory went from 27
to 19 MB with 180 tiles and from 32 to 24 MB with 1,800, against 17 and 18 MB for AppKit. Process
CPU stayed at 0.35 against 0.38 s and 0.46 against 0.56 s.

## Caveats

- The policy is two thresholds calibrated on these scenarios on this machine: 4,096 nodes and 256
  changes per frame. A scene near them may be on the wrong side.
- A border that is not opaque looks different on the two paths: the compositor blends it over the
  fill, the SDF shader does not.
- Each text color on the layers path has its own tinted copy of the rows of the atlas in use.
- Nothing here was tested on iOS, where the layer tree should work the same way.
