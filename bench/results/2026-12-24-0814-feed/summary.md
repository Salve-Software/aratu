- **date:** 2026-12-24 08:14 -0300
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

### `scroll`, 1,000 posts (12 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-feed |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 91 | 94 | 128 |
| Frames per second | 119.3 | 119.3 | 119.7 |
| Frame interval p99, ms | 8.40 | 8.39 | 8.37 |
| Late frames | 2 | 3 | 2 |
| Main-thread work p50, µs | 142 | 166 | 2124 |
| Main-thread work p99, µs | 753 | 316 | 3607 |
| Process CPU, s | 0.27 | 0.46 | 1.35 |
| WindowServer CPU, s | 2.40 | 1.97 | 2.51 |
| Peak memory, MB | 22 | 99 | 20 |

### `scroll`, 100,000 posts (12 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-feed |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 96 | 102 | 124 |
| Frames per second | 119.4 | 119.6 | 119.7 |
| Frame interval p99, ms | 8.38 | 8.38 | 8.37 |
| Late frames | 2 | 1 | 2 |
| Main-thread work p50, µs | 132 | 178 | 2067 |
| Main-thread work p99, µs | 674 | 317 | 3572 |
| Process CPU, s | 0.27 | 0.47 | 1.35 |
| WindowServer CPU, s | 2.41 | 2.20 | 2.43 |
| Peak memory, MB | 22 | 96 | 20 |

### `fling`, 1,000 posts (60 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-feed |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 98 | 106 | 133 |
| Frames per second | 119.4 | 119.5 | 119.6 |
| Frame interval p99, ms | 8.37 | 8.36 | 8.36 |
| Late frames | 2 | 2 | 2 |
| Main-thread work p50, µs | 329 | 201 | 2492 |
| Main-thread work p99, µs | 1080 | 277 | 3764 |
| Process CPU, s | 0.34 | 0.47 | 1.61 |
| WindowServer CPU, s | 2.35 | 2.40 | 2.47 |
| Peak memory, MB | 24 | 96 | 21 |

### `fling`, 100,000 posts (60 points scrolled per frame)

| Measure | aratu | aratu-surface | appkit-feed |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 102 | 105 | 137 |
| Frames per second | 119.4 | 119.6 | 119.6 |
| Frame interval p99, ms | 8.37 | 8.36 | 8.36 |
| Late frames | 2 | 2 | 2 |
| Main-thread work p50, µs | 319 | 195 | 2448 |
| Main-thread work p99, µs | 769 | 278 | 3784 |
| Process CPU, s | 0.34 | 0.44 | 1.59 |
| WindowServer CPU, s | 2.33 | 2.38 | 2.44 |
| Peak memory, MB | 23 | 96 | 20 |
