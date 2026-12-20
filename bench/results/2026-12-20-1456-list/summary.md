- **date:** 2026-12-20 14:56 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** ce525a2
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **runs repeated after a disturbance:** 0
- **frames per run:** 600
- **repetitions:** 3, in forward and reverse order, after one warm-up run per arm; the table shows the median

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
