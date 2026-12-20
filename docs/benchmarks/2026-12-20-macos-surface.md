# Presenting without `CAMetalLayer` on macOS

**Date:** 2026-12-20. **Raw data:** `bench/results/2026-12-20-0900-tiles/`, `2026-12-20-0917-rects/`
(`churn`) and `2026-12-20-0922-rects/` (`pan`).

The 2026-12-19 report showed that Aratu lost on process CPU, on small screens, because of the price
of presenting through `CAMetalLayer`. This one measures the ideas for escaping that floor
(ADR-0009), one at a time, and then the two suites with what was kept.

It is still a signal, not a verdict: one Mac, with the machine in use during the measurements. The
laptop is now on AC power; the numbers are not directly comparable with the earlier ones, on battery.

## Conditions

- **date:** 2026-12-20 09:00 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **display:** 120 Hz; window of 432 x 900 points in `tiles` and of 1200 x 800 in `rects`
- **commands:** `python3 bench/floor.py`, `python3 bench/ab.py ...`,
  `python3 bench/run.py --suite tiles --reps 3`, `--suite rects --scenarios pan --reps 3` and
  `--suite rects --scenarios churn`

## The floor of each way of presenting

Minimal Swift program (`bench/macos/present-floor`), 600 frames, median of 3 interleaved runs,
process CPU per frame read from `wait4`:

| What the program does per frame | user | kernel | total |
| --- | ---: | ---: | ---: |
| nothing, only receives the display link | 77 µs | 29 µs | 106 µs |
| changes the color of one CALayer | 181 µs | 62 µs | 243 µs |
| changes the color of nine CALayers | 220 µs | 71 µs | 291 µs |
| writes 44 x 44 pixels into a surface and sets it as contents | 160 µs | 90 µs | 249 µs |
| one Metal render pass into a surface, without presenting | 217 µs | 253 µs | 470 µs |
| the same, with an unretained command buffer | 189 µs | 217 µs | 406 µs |
| render pass and contents, without waiting for the GPU | 261 µs | 239 µs | 500 µs |
| render pass, and contents when the GPU schedules it | 267 µs | 239 µs | 506 µs |
| render pass, waits for the GPU to schedule it, contents | 276 µs | 244 µs | 520 µs |
| render pass presented through CAMetalLayer | 345 µs | 353 µs | 698 µs |
| the same, driven by CAMetalDisplayLink | 313 µs | 351 µs | 664 µs |

Three things come out of this. Replacing `CAMetalLayer` with a surface as `contents` takes off about
180 µs (698 to 520). An empty render pass costs about 260 µs more than writing the pixels from the
CPU (506 to 520 versus 249). And putting pixels into the surface from the CPU, with no GPU at all,
costs less than changing nine native layers (249 versus 291).

## Each idea, measured in Aratu

`tiles` with 180 tiles, 600 frames, median of 5 interleaved runs (`bench/ab.py`); in parentheses,
from the lowest to the highest value.

**Pacing by display link and presentation through a surface**

| Measure | old loop | display link | surface | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Frame interval p99, ms | 8.80 | 8.75 | 8.42 | 8.36 |
| Main-thread work p50, µs | 248 | 241 | 483 | 404 |
| CPU per frame, user, µs | 481 | 501 | 412 | 414 |
| CPU per frame, kernel, µs | 391 | 376 | 252 | 80 |
| CPU per frame, µs | 870 (830 to 894) | 869 (860 to 891) | 665 (602 to 716) | 498 (415 to 527) |
| Peak memory, MB | 89 | 89 | 95 | 17 |

The display link alone barely changes anything: frame pacing still depended on `nextDrawable`. The
surface takes 204 µs of CPU off each frame and brings frame pacing close to AppKit's. User-mode CPU
ties with AppKit's; what remains is kernel. In exchange, the main thread now waits for the GPU to
schedule the frame before handing over the surface.

**Handing over the surface off the main thread**

| Measure | waiting | in the handler | CAMetalLayer | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Main-thread work p50, µs | 472 | 226 | 243 | 418 |
| Main-thread work p99, µs | 850 | 402 | 348 | 749 |
| CPU per frame, µs | 638 (598 to 722) | 702 (659 to 740) | 875 (852 to 989) | 517 (471 to 561) |
| Frame interval p99, ms | 8.46 | 8.46 | 8.93 | 8.37 |

Swapping `contents` in the handler that Metal calls when it schedules the frame gives the main
thread back, at the cost of about 60 µs of CPU, with the ranges overlapping. It was kept.

**Unretained command buffer: discarded**

| CPU per frame, µs | retained | unretained |
| --- | ---: | ---: |
| presenting through a surface | 688 (651 to 731) | 710 (659 to 743) |
| presenting through CAMetalLayer | 876 (816 to 959) | 795 (770 to 966) |

The probe promised 64 µs. In Aratu the effect disappears into the noise, in one direction on one
path and the opposite on the other, and the technique requires waiting for the GPU before replacing
any buffer. It did not go in.

**How many surfaces.** Three sustain 119 fps in `rects` and in `tiles`. Letting the set grow kept a
fourth one forever, after the burst of frames at startup: 15 MB in the `rects` window. The limit
ended up at three; a frame that finds no free surface is retried on the next vsync.

## The suites, with the surface as the default on macOS

`aratu` presents through a surface; `aratu-metal` is the same binary with `--backend metal`
(`CAMetalLayer`).

### `flip`, 180 elements (8 changing per frame)

| Measure | aratu | aratu-metal | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 104 | 107 | 146 | 119 |
| Frames per second | 119.5 | 119.1 | 119.3 | 119.9 |
| Frame interval p99, ms | 8.42 | 9.15 | 8.43 | 8.37 |
| Late frames | 1 | 3 | 1 | 0 |
| Main-thread work p50, µs | 227 | 230 | 514 | 345 |
| Main-thread work p99, µs | 393 | 381 | 846 | 734 |
| Process CPU, s | 0.54 | 0.62 | 0.98 | 0.36 |
| WindowServer CPU, s | 2.34 | 2.28 | 2.25 | 2.27 |
| Peak memory, MB | 96 | 90 | 142 | 17 |

### `flip`, 1,800 elements (8 changing per frame)

| Measure | aratu | aratu-metal | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 113 | 110 | 155 | 116 |
| Frames per second | 119.3 | 118.6 | 119.2 | 119.9 |
| Frame interval p99, ms | 8.52 | 9.94 | 8.58 | 8.41 |
| Late frames | 1 | 4 | 2 | 0 |
| Main-thread work p50, µs | 280 | 270 | 634 | 726 |
| Main-thread work p99, µs | 515 | 422 | 848 | 1532 |
| Process CPU, s | 0.55 | 0.64 | 1.05 | 0.59 |
| WindowServer CPU, s | 2.33 | 2.31 | 2.42 | 2.20 |
| Peak memory, MB | 99 | 94 | 145 | 18 |

### `pan`, 1,000 elements (none changing per frame)

| Measure | aratu | aratu-metal | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 117 | 105 | 148 | 116 |
| Frames per second | 118.9 | 119.2 | 119.6 | 119.6 |
| Frame interval p99, ms | 8.62 | 8.96 | 8.67 | 8.36 |
| Late frames | 3 | 3 | 1 | 2 |
| Main-thread work p50, µs | 137 | 126 | 420 | 271 |
| Main-thread work p99, µs | 223 | 198 | 598 | 505 |
| Process CPU, s | 0.49 | 0.55 | 0.94 | 0.32 |
| WindowServer CPU, s | 2.34 | 2.40 | 2.44 | 2.26 |
| Peak memory, MB | 124 | 109 | 170 | 17 |

### `pan`, 10,000 elements (none changing per frame)

| Measure | aratu | aratu-metal | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 112 | 105 | 163 | 159 |
| Frames per second | 119.1 | 119.2 | 119.2 | 119.1 |
| Frame interval p99, ms | 8.49 | 8.99 | 8.94 | 8.38 |
| Late frames | 2 | 2 | 1 | 3 |
| Main-thread work p50, µs | 113 | 125 | 398 | 1872 |
| Main-thread work p99, µs | 213 | 192 | 642 | 2296 |
| Process CPU, s | 0.46 | 0.55 | 0.89 | 1.24 |
| WindowServer CPU, s | 2.30 | 2.31 | 2.32 | 3.25 |
| Peak memory, MB | 125 | 110 | 173 | 27 |

### `pan`, 100,000 elements (none changing per frame)

| Measure | aratu | aratu-metal | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 140 | 150 | 182 | 640 |
| Frames per second | 119.1 | 118.7 | 119.0 | 113.4 |
| Frame interval p99, ms | 8.54 | 9.79 | 9.61 | 13.95 |
| Late frames | 2 | 3 | 3 | 9 |
| Main-thread work p50, µs | 140 | 142 | 431 | 6986 |
| Main-thread work p99, µs | 220 | 210 | 655 | 11252 |
| Process CPU, s | 0.52 | 0.62 | 1.01 | 5.27 |
| WindowServer CPU, s | 2.38 | 2.40 | 2.44 | 7.51 |
| Peak memory, MB | 135 | 120 | 183 | 149 |

### `churn`, 1,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-metal | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 94 | 105 | 143 | 129 |
| Frames per second | 119.3 | 119.4 | 119.4 | 119.7 |
| Frame interval p99, ms | 8.51 | 9.29 | 8.61 | 8.36 |
| Late frames | 2 | 1 | 2 | 2 |
| Main-thread work p50, µs | 134 | 146 | 458 | 708 |
| Main-thread work p99, µs | 244 | 212 | 687 | 1162 |
| Process CPU, s | 0.46 | 0.58 | 0.98 | 0.63 |
| WindowServer CPU, s | 2.37 | 2.43 | 2.44 | 2.63 |
| Peak memory, MB | 124 | 109 | 174 | 17 |

### `churn`, 10,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-metal | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 108 | 117 | 128 | 157 |
| Frames per second | 119.3 | 119.4 | 119.4 | 119.4 |
| Frame interval p99, ms | 8.58 | 8.87 | 8.53 | 8.46 |
| Late frames | 2 | 2 | 1 | 2 |
| Main-thread work p50, µs | 142 | 146 | 523 | 2331 |
| Main-thread work p99, µs | 261 | 221 | 787 | 3113 |
| Process CPU, s | 0.48 | 0.60 | 1.01 | 1.50 |
| WindowServer CPU, s | 2.34 | 2.45 | 2.46 | 3.73 |
| Peak memory, MB | 126 | 114 | 172 | 27 |

### `churn`, 100,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-metal | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 106 | 128 | 185 | 700 |
| Frames per second | 119.5 | 119.1 | 119.4 | 105.4 |
| Frame interval p99, ms | 8.48 | 9.07 | 8.85 | 21.84 |
| Late frames | 1 | 2 | 2 | 46 |
| Main-thread work p50, µs | 147 | 153 | 549 | 7232 |
| Main-thread work p99, µs | 266 | 242 | 737 | 20930 |
| Process CPU, s | 0.50 | 0.61 | 1.09 | 4.97 |
| WindowServer CPU, s | 2.40 | 2.40 | 2.48 | 7.58 |
| Peak memory, MB | 138 | 120 | 184 | 148 |

## Reading

**Against `CAMetalLayer`.** Process CPU drops in all eight cases, from 0.55-0.64 s to 0.46-0.55 s
over 600 frames, and frame pacing improves from 8.9-9.9 ms to 8.4-8.6 ms at p99. Main-thread work
stays the same at the median and a little higher in the tail (in the worst case, 515 versus 422 µs
at p99). Memory goes up by the size of one surface: 5 to 6 MB in the `tiles` window, 12 to 18 MB in
the `rects` one.

**Against AppKit.** Aratu wins on main-thread work in all eight cases and on startup in seven (it
ties in `rects` with 1,000 static quads, 117 versus 116 ms). On process CPU it wins in six of the
eight: it loses only on the two small screens where almost nothing changes, `tiles` with 180 tiles
(0.54 versus 0.36 s) and `rects` with 1,000 static quads (0.49 versus 0.32 s). With 1,800 tiles it
now wins (0.55 versus 0.59 s). Frame pacing ended up within 0.3 ms of AppKit's on the small scenes
and well ahead on the large ones. On memory it loses up to 10,000 elements.

**What is still missing for the small screens.** The difference is the submission to the GPU, which
AppKit does not do. The probe says that writing into the surface from the CPU costs 249 µs per
frame, versus 500 for a render pass: rasterizing small damage on the CPU is the next experiment.

## Caveats

- The machine was in use during the measurements. The harness repeated on its own the runs in which
  the frame rate collapsed (the display went to 60 Hz at least once), but a smaller disturbance gets
  through.
- The `rects` suite had 3 repetitions in `pan` and 2 in `churn`.
- The colors of the surface path were checked by capturing the window: identical to those of
  `CAMetalLayer`, after tagging the surfaces as sRGB.
- None of this was tested on iOS, which stays on `CAMetalLayer`.
