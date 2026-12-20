- **date:** 2026-12-20 13:37 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** cebe04f
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **runs repeated after a disturbance:** 0
- **frames per run:** 600
- **repetitions:** 3, in forward and reverse order, after one warm-up run per arm; the table shows the median

### `flip`, 180 elements (8 changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 96 | 101 | 148 | 122 |
| Frames per second | 119.7 | 119.3 | 119.2 | 119.7 |
| Frame interval p99, ms | 8.45 | 8.42 | 9.21 | 8.36 |
| Late frames | 1 | 1 | 2 | 1 |
| Main-thread work p50, µs | 312 | 236 | 539 | 430 |
| Main-thread work p99, µs | 488 | 361 | 877 | 772 |
| Process CPU, s | 0.35 | 0.51 | 1.03 | 0.38 |
| WindowServer CPU, s | 2.52 | 2.57 | 2.36 | 2.45 |
| Peak memory, MB | 19 | 96 | 147 | 17 |

### `flip`, 1,800 elements (8 changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 107 | 112 | 152 | 121 |
| Frames per second | 119.1 | 119.3 | 119.1 | 119.9 |
| Frame interval p99, ms | 8.43 | 8.51 | 9.13 | 8.37 |
| Late frames | 1 | 1 | 2 | 1 |
| Main-thread work p50, µs | 423 | 285 | 684 | 653 |
| Main-thread work p99, µs | 825 | 460 | 978 | 1419 |
| Process CPU, s | 0.46 | 0.56 | 1.15 | 0.56 |
| WindowServer CPU, s | 2.31 | 2.52 | 2.39 | 2.36 |
| Peak memory, MB | 24 | 100 | 145 | 18 |
