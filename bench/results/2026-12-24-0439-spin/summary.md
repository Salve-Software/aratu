- **date:** 2026-12-24 04:39 -0300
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

### `spin`, 180 tiles, all turning

| Measure | aratu | aratu-metal | appkit-tiles |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 90 | 93 | 119 |
| Frames per second | 119.5 | 119.4 | 119.7 |
| Frame interval p99, ms | 8.38 | 8.81 | 8.37 |
| Late frames | 2 | 1 | 1 |
| Main-thread work p50, µs | 635 | 339 | 454 |
| Main-thread work p99, µs | 759 | 451 | 696 |
| Process CPU, s | 0.53 | 0.61 | 0.42 |
| WindowServer CPU, s | 2.48 | 2.17 | 2.50 |
| Peak memory, MB | 19 | 90 | 17 |

### `spin`, 1,800 tiles, all turning

| Measure | aratu | aratu-metal | appkit-tiles |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 97 | 101 | 126 |
| Frames per second | 119.2 | 119.3 | 119.9 |
| Frame interval p99, ms | 8.36 | 8.80 | 8.39 |
| Late frames | 2 | 2 | 1 |
| Main-thread work p50, µs | 1693 | 1591 | 2059 |
| Main-thread work p99, µs | 1925 | 1862 | 2438 |
| Process CPU, s | 1.28 | 1.23 | 1.32 |
| WindowServer CPU, s | 2.19 | 2.13 | 3.08 |
| Peak memory, MB | 107 | 99 | 20 |
