- **date:** 2026-12-20 08:50 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** 9cd2919
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **frames per run:** 600
- **repetitions:** 3, in forward and reverse order, after one warm-up run per arm; the table shows the median

### `flip`, 180 elements (8 changing per frame)

| Measure | aratu | aratu-metal | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 110 | 103 | 136 | 110 |
| Frames per second | 119.4 | 119.4 | 119.1 | 120.0 |
| Frame interval p99, ms | 8.45 | 8.81 | 8.83 | 8.39 |
| Late frames | 1 | 1 | 1 | 0 |
| Main-thread work p50, µs | 220 | 242 | 533 | 416 |
| Main-thread work p99, µs | 395 | 346 | 796 | 746 |
| Process CPU, s | 0.50 | 0.63 | 1.00 | 0.38 |
| WindowServer CPU, s | 2.47 | 2.39 | 2.42 | 2.47 |
| Peak memory, MB | 95 | 89 | 141 | 17 |

### `flip`, 1,800 elements (8 changing per frame)

| Measure | aratu | aratu-metal | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 110 | 113 | 130 | 134 |
| Frames per second | 119.2 | 119.0 | 119.3 | 119.7 |
| Frame interval p99, ms | 8.47 | 9.10 | 8.94 | 8.40 |
| Late frames | 1 | 4 | 1 | 1 |
| Main-thread work p50, µs | 269 | 299 | 654 | 713 |
| Main-thread work p99, µs | 472 | 435 | 933 | 1438 |
| Process CPU, s | 0.53 | 0.66 | 1.09 | 0.60 |
| WindowServer CPU, s | 2.48 | 2.43 | 2.39 | 2.30 |
| Peak memory, MB | 99 | 93 | 145 | 18 |
