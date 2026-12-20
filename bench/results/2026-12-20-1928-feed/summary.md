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
- **repetitions:** 3, in forward and reverse order, after one warm-up run per arm; the table shows the median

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
