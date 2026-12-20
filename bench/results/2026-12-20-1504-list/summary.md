- **date:** 2026-12-20 15:04 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** 4b598f1
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **runs repeated after a disturbance:** 0
- **frames per run:** 600
- **repetitions:** 3, in forward and reverse order, after one warm-up run per arm; the table shows the median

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
