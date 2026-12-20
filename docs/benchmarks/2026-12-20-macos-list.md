# A virtualized list against `NSTableView`, on macOS

**Date:** 2026-12-20. **Raw data:** `bench/results/2026-12-20-1504-list/`.

The first scrolling scenario: a list of rows with a rounded panel, a round badge and two lines of
text, scrolled by a fixed step on every frame. Aratu's side is `examples/list` on the `list`
element (ADR-0012): only the rows near the view are mounted, a row that scrolls out is given the
index that scrolled in, and a frame of scrolling sets one layer offset. The native side is
`bench/macos/appkit-list`, an `NSTableView` that reuses its row views.

A signal, not a verdict: one Mac, no phone yet.

## Conditions

- **date:** 2026-12-20 15:04 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **runs repeated after a disturbance:** 0
- **frames per run:** 600
- **repetitions:** 3, in forward and reverse order, after one warm-up run per arm; the table shows the median
- **display:** 120 Hz; a 432 x 900 point window; rows 64 points tall, 8 apart
- **command:** `python3 bench/run.py --suite list --reps 3`
- **arms:** `aratu` is the adaptive default, which stays on compositor layers here;
  `aratu-surface` forces Metal; `appkit-list` is the native arm

## Results

### `scroll`, 1,000 rows (12 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-list |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 114 | 122 | 136 |
| Frames per second | 119.3 | 119.2 | 120.0 |
| Frame interval p99, ms | 8.82 | 8.87 | 8.62 |
| Late frames | 1 | 1 | 0 |
| Main-thread work p50, µs | 118 | 155 | 1657 |
| Main-thread work p99, µs | 810 | 499 | 3703 |
| Process CPU, s | 0.32 | 0.53 | 1.21 |
| WindowServer CPU, s | 2.01 | 2.40 | 2.41 |
| Peak memory, MB | 19 | 96 | 18 |

### `scroll`, 100,000 rows (12 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-list |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 118 | 134 | 141 |
| Frames per second | 119.4 | 119.4 | 119.8 |
| Frame interval p99, ms | 8.73 | 8.77 | 8.57 |
| Late frames | 1 | 2 | 1 |
| Main-thread work p50, µs | 119 | 158 | 1720 |
| Main-thread work p99, µs | 809 | 487 | 3520 |
| Process CPU, s | 0.33 | 0.54 | 1.24 |
| WindowServer CPU, s | 1.95 | 2.38 | 2.41 |
| Peak memory, MB | 19 | 101 | 18 |

### `fling`, 1,000 rows (60 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-list |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 118 | 131 | 150 |
| Frames per second | 119.2 | 119.1 | 119.7 |
| Frame interval p99, ms | 8.85 | 8.83 | 8.41 |
| Late frames | 2 | 3 | 1 |
| Main-thread work p50, µs | 354 | 293 | 2283 |
| Main-thread work p99, µs | 722 | 547 | 4423 |
| Process CPU, s | 0.43 | 0.61 | 1.52 |
| WindowServer CPU, s | 2.04 | 2.39 | 2.42 |
| Peak memory, MB | 19 | 101 | 19 |

### `fling`, 100,000 rows (60 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-list |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 126 | 129 | 150 |
| Frames per second | 119.1 | 119.0 | 119.7 |
| Frame interval p99, ms | 8.76 | 8.81 | 8.69 |
| Late frames | 2 | 2 | 1 |
| Main-thread work p50, µs | 342 | 289 | 2304 |
| Main-thread work p99, µs | 692 | 574 | 4335 |
| Process CPU, s | 0.41 | 0.61 | 1.53 |
| WindowServer CPU, s | 2.01 | 2.18 | 2.47 |
| Peak memory, MB | 19 | 96 | 19 |

## Reading

- **Process CPU**: 0.32 to 0.43 s for Aratu against 1.21 to 1.53 s for `NSTableView`, 3.5 to 3.8
  times less in each of the four cases.
- **Main-thread work per frame**: 118 and 119 µs against 1,657 and 1,720 µs at 12 points per
  frame, and 354 and 342 µs against 2,283 and 2,304 µs at 60. At 60 points per frame a row is
  recycled on almost every frame.
- **Time to first frame**: 114 to 126 ms against 136 to 150 ms.
- **The length of the list does not show**: 1,000 and 100,000 rows cost the same on both sides.
- **Peak memory**: 19 MB against 18 to 19 MB. Behind by 1 MB at 12 points per frame, level at 60.
- **Frame interval p99**: behind in the four cases, by 0.07 to 0.44 ms (8.73 to 8.85 ms against
  8.41 to 8.69 ms).
- **Metal costs more here**: forcing the surface backend raises process CPU to 0.53 to 0.61 s and
  peak memory to 96 to 101 MB. Its 99th percentile of frame work is lower (487 to 574 µs against
  692 to 810 µs). The UI's share of a frame that recycles a row is 7 µs (`time_list_scrolling`),
  so the rest of those frames is in the backends; it has not been broken down.

## Caveats

- Both sides scroll by setting a position on the display link's tick. A finger on a trackpad
  goes through `NSScrollView`'s own event handling, which this does not measure.
- The native arm is one reasonable `NSTableView`: layer-backed, fixed row height, `NSTextField`
  labels. Another cell design would move its numbers.
- Aratu's `list` only takes rows of one height.
- No device, and no iOS arm yet: the `UITableView` comparison is the one that matters.
