- **date:** 2026-12-24 04:35 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** 2bdc5ad
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **runs repeated after a disturbance:** 0
- **frames per run:** 600
- **repetitions:** 2, in forward and reverse order, after one warm-up run per arm; the table shows the median

### `scroll`, 1,000 rows (12 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-list |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 89 | 103 | 124 |
| Frames per second | 119.6 | 119.5 | 119.8 |
| Frame interval p99, ms | 8.38 | 8.35 | 8.34 |
| Late frames | 2 | 2 | 2 |
| Main-thread work p50, µs | 106 | 142 | 1516 |
| Main-thread work p99, µs | 470 | 276 | 2324 |
| Process CPU, s | 0.24 | 0.41 | 1.08 |
| WindowServer CPU, s | 1.93 | 2.33 | 2.25 |
| Peak memory, MB | 19 | 95 | 18 |

### `scroll`, 100,000 rows (12 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-list |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 95 | 93 | 125 |
| Frames per second | 119.5 | 119.6 | 119.8 |
| Frame interval p99, ms | 8.36 | 8.36 | 8.34 |
| Late frames | 2 | 1 | 2 |
| Main-thread work p50, µs | 106 | 137 | 1541 |
| Main-thread work p99, µs | 463 | 259 | 2400 |
| Process CPU, s | 0.24 | 0.39 | 1.11 |
| WindowServer CPU, s | 1.57 | 2.33 | 2.33 |
| Peak memory, MB | 19 | 95 | 19 |

### `fling`, 1,000 rows (60 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-list |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 86 | 99 | 122 |
| Frames per second | 119.6 | 119.4 | 119.8 |
| Frame interval p99, ms | 8.39 | 8.37 | 8.35 |
| Late frames | 1 | 2 | 0 |
| Main-thread work p50, µs | 222 | 200 | 2080 |
| Main-thread work p99, µs | 459 | 318 | 2990 |
| Process CPU, s | 0.29 | 0.43 | 1.41 |
| WindowServer CPU, s | 1.63 | 2.02 | 2.43 |
| Peak memory, MB | 20 | 95 | 19 |

### `fling`, 100,000 rows (60 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-list |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 91 | 95 | 118 |
| Frames per second | 119.3 | 119.6 | 119.4 |
| Frame interval p99, ms | 8.41 | 8.44 | 8.38 |
| Late frames | 2 | 1 | 4 |
| Main-thread work p50, µs | 239 | 216 | 2266 |
| Main-thread work p99, µs | 520 | 342 | 3458 |
| Process CPU, s | 0.30 | 0.45 | 1.47 |
| WindowServer CPU, s | 1.78 | 2.02 | 2.57 |
| Peak memory, MB | 20 | 95 | 19 |
