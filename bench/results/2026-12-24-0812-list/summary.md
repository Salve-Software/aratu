- **date:** 2026-12-24 08:12 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** f868242
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **runs repeated after a disturbance:** 0
- **frames per run:** 600
- **repetitions:** 2, in forward and reverse order, after one warm-up run per arm; the table shows the median

### `scroll`, 1,000 rows (12 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-list |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 90 | 96 | 121 |
| Frames per second | 119.6 | 119.5 | 120.0 |
| Frame interval p99, ms | 8.40 | 8.39 | 8.36 |
| Late frames | 1 | 1 | 0 |
| Main-thread work p50, µs | 114 | 152 | 1722 |
| Main-thread work p99, µs | 564 | 332 | 2987 |
| Process CPU, s | 0.24 | 0.42 | 1.19 |
| WindowServer CPU, s | 1.89 | 2.28 | 2.53 |
| Peak memory, MB | 19 | 94 | 18 |

### `scroll`, 100,000 rows (12 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-list |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 91 | 100 | 122 |
| Frames per second | 119.4 | 119.2 | 119.6 |
| Frame interval p99, ms | 8.41 | 8.41 | 8.38 |
| Late frames | 2 | 3 | 2 |
| Main-thread work p50, µs | 134 | 163 | 1758 |
| Main-thread work p99, µs | 576 | 352 | 3056 |
| Process CPU, s | 0.25 | 0.42 | 1.19 |
| WindowServer CPU, s | 1.82 | 2.00 | 2.55 |
| Peak memory, MB | 19 | 94 | 18 |

### `fling`, 1,000 rows (60 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-list |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 91 | 94 | 126 |
| Frames per second | 119.5 | 119.5 | 119.6 |
| Frame interval p99, ms | 8.39 | 8.39 | 8.38 |
| Late frames | 2 | 2 | 2 |
| Main-thread work p50, µs | 259 | 197 | 2271 |
| Main-thread work p99, µs | 747 | 322 | 3565 |
| Process CPU, s | 0.30 | 0.43 | 1.45 |
| WindowServer CPU, s | 1.92 | 1.83 | 2.58 |
| Peak memory, MB | 19 | 95 | 18 |

### `fling`, 100,000 rows (60 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-list |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 92 | 94 | 118 |
| Frames per second | 119.5 | 119.4 | 119.7 |
| Frame interval p99, ms | 8.38 | 8.43 | 8.37 |
| Late frames | 1 | 2 | 2 |
| Main-thread work p50, µs | 269 | 203 | 2311 |
| Main-thread work p99, µs | 998 | 300 | 3558 |
| Process CPU, s | 0.30 | 0.45 | 1.51 |
| WindowServer CPU, s | 2.12 | 1.89 | 2.52 |
| Peak memory, MB | 19 | 95 | 19 |
