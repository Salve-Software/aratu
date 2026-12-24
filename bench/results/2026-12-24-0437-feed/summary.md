- **date:** 2026-12-24 04:37 -0300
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

### `scroll`, 1,000 posts (12 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-feed |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 88 | 104 | 127 |
| Frames per second | 119.6 | 119.2 | 119.7 |
| Frame interval p99, ms | 8.39 | 8.41 | 8.38 |
| Late frames | 2 | 4 | 1 |
| Main-thread work p50, µs | 132 | 160 | 2109 |
| Main-thread work p99, µs | 751 | 328 | 3522 |
| Process CPU, s | 0.26 | 0.42 | 1.38 |
| WindowServer CPU, s | 2.18 | 1.82 | 2.52 |
| Peak memory, MB | 23 | 98 | 20 |

### `scroll`, 100,000 posts (12 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-feed |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 94 | 97 | 127 |
| Frames per second | 119.4 | 119.3 | 119.5 |
| Frame interval p99, ms | 8.38 | 8.38 | 8.38 |
| Late frames | 2 | 2 | 3 |
| Main-thread work p50, µs | 136 | 163 | 2096 |
| Main-thread work p99, µs | 697 | 326 | 3558 |
| Process CPU, s | 0.26 | 0.45 | 1.34 |
| WindowServer CPU, s | 2.39 | 1.85 | 2.51 |
| Peak memory, MB | 23 | 100 | 20 |

### `fling`, 1,000 posts (60 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-feed |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 95 | 100 | 127 |
| Frames per second | 119.4 | 119.5 | 119.6 |
| Frame interval p99, ms | 8.38 | 8.39 | 8.37 |
| Late frames | 2 | 1 | 2 |
| Main-thread work p50, µs | 400 | 201 | 2663 |
| Main-thread work p99, µs | 1783 | 337 | 4297 |
| Process CPU, s | 0.38 | 0.46 | 1.75 |
| WindowServer CPU, s | 2.25 | 1.92 | 2.47 |
| Peak memory, MB | 24 | 98 | 21 |

### `fling`, 100,000 posts (60 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-feed |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 91 | 94 | 130 |
| Frames per second | 119.2 | 119.4 | 119.8 |
| Frame interval p99, ms | 8.41 | 8.39 | 8.38 |
| Late frames | 2 | 4 | 1 |
| Main-thread work p50, µs | 374 | 215 | 2701 |
| Main-thread work p99, µs | 1702 | 333 | 4432 |
| Process CPU, s | 0.38 | 0.49 | 1.73 |
| WindowServer CPU, s | 2.27 | 2.11 | 2.56 |
| Peak memory, MB | 24 | 100 | 21 |
