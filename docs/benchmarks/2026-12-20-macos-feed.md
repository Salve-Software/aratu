# A feed with images against `NSTableView`, on macOS

**Date:** 2026-12-20. **Raw data:** `bench/results/2026-12-20-1928-feed/`.

A list of posts: a rounded panel, a round 44-point avatar decoded from one of 16 PNGs of
128 x 128, a bold 15-point name with a 13-point time beside it, and a 15-point post wrapped
to at most two lines that ends in an ellipsis. Rows are 96 points tall, 8 apart, scrolled by a
fixed step on every frame. Aratu's side is `examples/feed`, on `list`, `image` and `max_lines`.
The native side is `bench/macos/appkit-feed`, an `NSTableView` that reuses its row views, each
with an avatar `CALayer` showing an `NSImage` of the same file and three `NSTextField` labels,
the post one wrapping with `maximumNumberOfLines = 2` and `truncatesLastVisibleLine`.

A signal, not a verdict: one Mac, no phone.

## Conditions

- **date:** 2026-12-20 19:28 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** 9f0f185
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **runs repeated after a disturbance:** 0
- **frames per run:** 600
- **repetitions:** 3, in forward and reverse order, after one warm-up run per arm; the table
  shows the median
- **display:** 120 Hz; a 432 x 900 point window
- **command:** `python3 bench/run.py --suite feed --reps 3`
- **arms:** `aratu` is the adaptive default, which stays on compositor layers here;
  `aratu-surface` forces Metal; `appkit-feed` is the native arm

## Results

### `scroll`, 1,000 posts (12 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-feed |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 119 | 130 | 143 |
| Frames per second | 118.8 | 119.4 | 119.6 |
| Frame interval p99, ms | 8.69 | 8.68 | 8.47 |
| Late frames | 1 | 1 | 1 |
| Main-thread work p50, µs | 116 | 157 | 1836 |
| Main-thread work p99, µs | 1032 | 430 | 3708 |
| Process CPU, s | 0.32 | 0.53 | 1.31 |
| WindowServer CPU, s | 2.37 | 2.41 | 2.46 |
| Peak memory, MB | 23 | 104 | 20 |

### `scroll`, 100,000 posts (12 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-feed |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 123 | 121 | 173 |
| Frames per second | 118.9 | 119.4 | 119.8 |
| Frame interval p99, ms | 8.55 | 8.57 | 8.46 |
| Late frames | 1 | 1 | 1 |
| Main-thread work p50, µs | 107 | 161 | 1914 |
| Main-thread work p99, µs | 1110 | 438 | 3986 |
| Process CPU, s | 0.32 | 0.53 | 1.35 |
| WindowServer CPU, s | 2.31 | 2.42 | 2.49 |
| Peak memory, MB | 23 | 99 | 20 |

### `fling`, 1,000 posts (60 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-feed |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 119 | 124 | 162 |
| Frames per second | 118.8 | 119.1 | 119.5 |
| Frame interval p99, ms | 8.77 | 8.76 | 8.58 |
| Late frames | 2 | 3 | 3 |
| Main-thread work p50, µs | 383 | 237 | 2288 |
| Main-thread work p99, µs | 1265 | 496 | 4372 |
| Process CPU, s | 0.45 | 0.60 | 1.56 |
| WindowServer CPU, s | 2.41 | 2.39 | 2.55 |
| Peak memory, MB | 23 | 99 | 20 |

### `fling`, 100,000 posts (60 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-feed |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 133 | 149 | 157 |
| Frames per second | 119.0 | 119.1 | 119.7 |
| Frame interval p99, ms | 8.64 | 8.72 | 8.59 |
| Late frames | 2 | 2 | 3 |
| Main-thread work p50, µs | 421 | 221 | 2359 |
| Main-thread work p99, µs | 1335 | 493 | 5062 |
| Process CPU, s | 0.49 | 0.57 | 1.57 |
| WindowServer CPU, s | 2.48 | 2.23 | 2.51 |
| Peak memory, MB | 23 | 99 | 21 |

## Reading

- **Process CPU**: 0.32 to 0.49 s for Aratu against 1.31 to 1.57 s for `NSTableView`, 3.2 to 4.2
  times less in each of the four cases.
- **Main-thread work per frame**: 107 and 116 µs against 1,836 and 1,914 µs at 12 points per
  frame; 383 and 421 µs against 2,288 and 2,359 µs at 60, where a row enters on most frames.
- **Its 99th percentile**: 1,032 to 1,335 µs on layers against 3,708 to 5,062 µs, and 430 to 496
  µs when Metal is forced. On layers each glyph is a `CALayer`, and a row that enters rewrites
  the contents rectangle of each of its glyphs.
- **Time to first frame**: 119 to 133 ms against 143 to 173 ms.
- **The length of the feed does not show** on either side.
- **Peak memory**: 23 MB against 20 to 21 MB, behind by 2 to 3 MB. Forcing Metal takes 99 to 104
  MB.
- **Frame interval p99**: behind in the four cases, by 0.05 to 0.23 ms.
- **WindowServer CPU** is about the same for all arms, 2.2 to 2.6 s.

## Caveats

- The avatars are decoded once per size and kept; both sides show 16 images over and over. A
  feed of unique photos would decode on almost every row.
- Text differs in detail: AppKit applies the system font's optical size and tracking, which
  Aratu does not, so its lines hold a few more characters.
- The native arm is one reasonable `NSTableView`: layer-backed, fixed row height, frames set in
  `layout`. Another cell design would move its numbers.
- No device, and no iOS arm yet.
