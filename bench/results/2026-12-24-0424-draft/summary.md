- **date:** 2026-12-24 04:24 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** 2bdc5ad
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **runs repeated after a disturbance:** 0
- **frames per run:** 600
- **repetitions:** 3, in forward and reverse order, after one warm-up run per arm; the table shows the median

### `write`, 20 paragraphs, a character a frame

| Measure | aratu | appkit-text |
| --- | ---: | ---: |
| Time to first frame, ms | 93 | 145 |
| Frames per second | 119.8 | 119.7 |
| Frame interval p99, ms | 8.36 | 8.38 |
| Late frames | 2 | 1 |
| Main-thread work p50, µs | 373 | 3321 |
| Main-thread work p99, µs | 1264 | 3713 |
| Process CPU, s | 0.42 | 2.31 |
| WindowServer CPU, s | 2.34 | 2.52 |
| Peak memory, MB | 25 | 103 |

### `write`, 200 paragraphs, a character a frame

| Measure | aratu | appkit-text |
| --- | ---: | ---: |
| Time to first frame, ms | 100 | 146 |
| Frames per second | 119.6 | 119.6 |
| Frame interval p99, ms | 8.37 | 8.35 |
| Late frames | 2 | 1 |
| Main-thread work p50, µs | 431 | 2933 |
| Main-thread work p99, µs | 1529 | 5109 |
| Process CPU, s | 0.46 | 2.04 |
| WindowServer CPU, s | 2.41 | 2.55 |
| Peak memory, MB | 26 | 105 |

### `write`, 2,000 paragraphs, a character a frame

| Measure | aratu | appkit-text |
| --- | ---: | ---: |
| Time to first frame, ms | 107 | 137 |
| Frames per second | 119.3 | 119.8 |
| Frame interval p99, ms | 8.37 | 8.35 |
| Late frames | 2 | 1 |
| Main-thread work p50, µs | 849 | 2924 |
| Main-thread work p99, µs | 3075 | 5053 |
| Process CPU, s | 0.71 | 2.03 |
| WindowServer CPU, s | 2.40 | 2.55 |
| Peak memory, MB | 36 | 108 |
