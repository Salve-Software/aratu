# A virtualized list against `NSTableView`, on macOS

**Date:** 2026-12-20. **Raw data:** `bench/results/2026-12-20-1456-list/`.

The first scrolling scenario: a list of rows with a rounded panel, a round badge and two lines of
text, scrolled by a fixed step on every frame. Aratu's side is `examples/list` on the `list`
element (ADR-0012): only the rows near the view are mounted, a row that scrolls out is given the
index that scrolled in, and a frame of scrolling sets one layer offset. The native side is
`bench/macos/appkit-list`, an `NSTableView` that reuses its row views.

A signal, not a verdict: one Mac, no phone yet.

## Conditions

- **date:** 2026-12-20 14:56 -0300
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
| Time to first frame, ms | 114 | 120 | 150 |
| Frames per second | 119.3 | 119.2 | 119.7 |
| Frame interval p99, ms | 8.55 | 8.79 | 8.65 |
| Late frames | 1 | 1 | 2 |
| Main-thread work p50, µs | 120 | 155 | 1743 |
| Main-thread work p99, µs | 810 | 493 | 3455 |
| Process CPU, s | 0.33 | 0.55 | 1.23 |
| WindowServer CPU, s | 2.10 | 2.42 | 2.38 |
| Peak memory, MB | 19 | 97 | 18 |

### `scroll`, 100,000 rows (12 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-list |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 133 | 130 | 140 |
| Frames per second | 119.5 | 119.4 | 119.8 |
| Frame interval p99, ms | 8.54 | 8.65 | 8.72 |
| Late frames | 1 | 1 | 1 |
| Main-thread work p50, µs | 120 | 154 | 1690 |
| Main-thread work p99, µs | 816 | 499 | 3580 |
| Process CPU, s | 0.33 | 0.54 | 1.20 |
| WindowServer CPU, s | 1.92 | 2.41 | 2.46 |
| Peak memory, MB | 19 | 96 | 18 |

### `fling`, 1,000 rows (60 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-list |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 126 | 106 | 135 |
| Frames per second | 119.2 | 119.3 | 119.7 |
| Frame interval p99, ms | 8.87 | 8.77 | 8.53 |
| Late frames | 2 | 2 | 1 |
| Main-thread work p50, µs | 346 | 284 | 2249 |
| Main-thread work p99, µs | 781 | 560 | 4307 |
| Process CPU, s | 0.40 | 0.58 | 1.48 |
| WindowServer CPU, s | 1.96 | 2.35 | 2.46 |
| Peak memory, MB | 19 | 96 | 19 |

### `fling`, 100,000 rows (60 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-list |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 121 | 125 | 143 |
| Frames per second | 118.7 | 119.2 | 119.7 |
| Frame interval p99, ms | 8.71 | 8.73 | 8.39 |
| Late frames | 2 | 1 | 1 |
| Main-thread work p50, µs | 342 | 297 | 2349 |
| Main-thread work p99, µs | 692 | 548 | 4497 |
| Process CPU, s | 0.42 | 0.60 | 1.57 |
| WindowServer CPU, s | 2.05 | 2.28 | 2.41 |
| Peak memory, MB | 19 | 96 | 18 |

## Reading

- **Process CPU**: 0.33 to 0.42 s for Aratu against 1.20 to 1.57 s for `NSTableView`, 3.6 to 3.7
  times less in each of the four cases.
- **Main-thread work per frame**: 120 µs against 1,690 to 1,743 µs at 12 points per frame, and
  342 to 346 µs against 2,249 to 2,349 µs at 60. At 60 points per frame a row is recycled on
  almost every frame.
- **Time to first frame**: 114 to 133 ms against 135 to 150 ms.
- **The length of the list does not show**: 1,000 and 100,000 rows cost the same on both sides.
- **Peak memory**: 19 MB against 18 to 19 MB. Behind by 1 MB in three cases, level in one.
- **Frame interval p99**: ahead at 12 points per frame (8.54 and 8.55 ms against 8.65 and
  8.72 ms), behind at 60 (8.71 and 8.87 ms against 8.39 and 8.53 ms).
- **Metal costs more here**: forcing the surface backend raises process CPU to 0.54 to 0.60 s and
  peak memory to 96 MB. Its 99th percentile of frame work is lower (493 to 560 µs against 692 to
  816 µs): a recycled row is a handful of instance writes there, and one layer update per glyph
  on the compositor path.

## Caveats

- Both sides scroll by setting a position on the display link's tick. A finger on a trackpad
  goes through `NSScrollView`'s own event handling, which this does not measure.
- The native arm is one reasonable `NSTableView`: layer-backed, fixed row height, `NSTextField`
  labels. Another cell design would move its numbers.
- Aratu's `list` only takes rows of one height.
- No device, and no iOS arm yet: the `UITableView` comparison is the one that matters.
