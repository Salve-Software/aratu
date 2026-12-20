# Aratu against AppKit on macOS: `rects` scenario, third round

**Date:** 2026-12-20. **Raw data:** `bench/results/2026-12-20-0003-rects/`.

Same scenario and same arms as `2026-12-19-macos-rects-metal.md`, measured again because the harness
changed in two places:

- **Warm-up.** Each arm runs once before measuring. The first run of a freshly compiled binary took
  as long as 583 ms to reach the first frame, and landed on whichever arm ran first; that is where
  Aratu's 264 ms with 1,000 quads in the previous round came from.
- **AppKit observer.** The main-thread work of `appkit-layers` is now measured after the Core
  Animation commit, and not possibly before it.

The Aratu code that this scenario exercises did not change. It is still a signal, not a verdict: one
Mac, on battery, two repetitions.

## Conditions

- **date:** 2026-12-20 00:03 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** Battery Power
- **commit:** 553f71e
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **frames per run:** 600
- **repetitions:** 2, in forward and reverse order, after one warm-up run per arm; the table shows
  the median
- **display:** 120 Hz, window of 1200 x 800 points (2400 x 1600 pixels)
- **command:** `python3 bench/run.py --suite rects`

## Results

### `pan`, 1,000 elements (none changing per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 97 | 169 | 118 |
| Frames per second | 119.3 | 119.4 | 119.8 |
| Frame interval p99, ms | 9.09 | 9.01 | 8.36 |
| Late frames | 2 | 2 | 1 |
| Main-thread work p50, µs | 146 | 397 | 279 |
| Main-thread work p99, µs | 218 | 630 | 489 |
| Process CPU, s | 0.53 | 0.86 | 0.32 |
| WindowServer CPU, s | 2.38 | 2.31 | 2.26 |
| Peak memory, MB | 109 | 173 | 17 |

### `pan`, 10,000 elements (none changing per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 101 | 142 | 162 |
| Frames per second | 119.2 | 119.5 | 119.1 |
| Frame interval p99, ms | 9.09 | 9.11 | 10.56 |
| Late frames | 2 | 1 | 6 |
| Main-thread work p50, µs | 131 | 385 | 1956 |
| Main-thread work p99, µs | 217 | 616 | 2567 |
| Process CPU, s | 0.52 | 0.84 | 1.30 |
| WindowServer CPU, s | 2.36 | 2.31 | 3.57 |
| Peak memory, MB | 110 | 171 | 27 |

### `pan`, 100,000 elements (none changing per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 111 | 162 | 607 |
| Frames per second | 119.1 | 119.4 | 116.0 |
| Frame interval p99, ms | 9.09 | 8.97 | 13.21 |
| Late frames | 2 | 2 | 8 |
| Main-thread work p50, µs | 128 | 396 | 6443 |
| Main-thread work p99, µs | 213 | 621 | 8816 |
| Process CPU, s | 0.52 | 0.88 | 4.63 |
| WindowServer CPU, s | 2.39 | 2.37 | 7.09 |
| Peak memory, MB | 119 | 185 | 148 |

### `churn`, 1,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 129 | 142 | 145 |
| Frames per second | 119.2 | 119.6 | 119.8 |
| Frame interval p99, ms | 9.01 | 9.02 | 8.37 |
| Late frames | 2 | 1 | 2 |
| Main-thread work p50, µs | 143 | 414 | 758 |
| Main-thread work p99, µs | 248 | 670 | 1472 |
| Process CPU, s | 0.53 | 0.84 | 0.63 |
| WindowServer CPU, s | 2.39 | 2.35 | 2.61 |
| Peak memory, MB | 109 | 171 | 17 |

### `churn`, 10,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 120 | 130 | 171 |
| Frames per second | 119.4 | 119.5 | 119.7 |
| Frame interval p99, ms | 9.04 | 9.08 | 8.51 |
| Late frames | 2 | 1 | 2 |
| Main-thread work p50, µs | 142 | 471 | 2365 |
| Main-thread work p99, µs | 242 | 755 | 3125 |
| Process CPU, s | 0.54 | 0.90 | 1.53 |
| WindowServer CPU, s | 2.32 | 2.34 | 3.88 |
| Peak memory, MB | 114 | 173 | 27 |

### `churn`, 100,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 117 | 165 | 673 |
| Frames per second | 119.1 | 119.2 | 107.2 |
| Frame interval p99, ms | 9.00 | 9.11 | 21.83 |
| Late frames | 2 | 2 | 56 |
| Main-thread work p50, µs | 143 | 494 | 7160 |
| Main-thread work p99, µs | 234 | 802 | 20841 |
| Process CPU, s | 0.54 | 0.98 | 5.02 |
| WindowServer CPU, s | 2.37 | 2.39 | 7.74 |
| Peak memory, MB | 120 | 182 | 148 |

## Reading

- **Startup:** Aratu reaches the first frame in 97 to 129 ms at every size. AppKit takes 118 to
  145 ms with 1,000 quads and 607 to 673 ms with 100,000.
- **Main-thread work:** 128 to 146 µs in Aratu, whatever the size. In AppKit, 279 µs with 1,000
  static quads, 758 µs with 1,000 moving and 7,160 µs with 100,000.
- **Process CPU:** Aratu stays at 0.52 to 0.54 s in every case. It loses only with 1,000 quads that
  do not move (0.53 versus 0.32 s); it wins the other five, from 0.53 versus 0.63 s up to 0.54
  versus 5.02 s.
- **Memory:** it loses up to 10,000 quads (109 versus 17 MB, 110 versus 27 MB) and wins with 100,000
  (119 versus 148 MB).
- **Frame pacing:** the p99 of Aratu's frame interval stays at 9.0 to 9.1 ms. AppKit's is 8.4 ms
  with 1,000 quads, 8.5 to 10.6 ms with 10,000 and 13 to 22 ms with 100,000.
- **WindowServer:** with Aratu it spends 2.3 to 2.4 s at any size. With AppKit, 3.6 to 3.9 s with
  10,000 quads and 7.1 to 7.7 s with 100,000: part of the cost of native layers does not show up in
  the process's accounting.

The CPU of the case in which Aratu loses is the floor of presenting through `CAMetalLayer`, measured
in `2026-12-19-macos-tiles.md`; the proposal for escaping it is ADR-0009.
