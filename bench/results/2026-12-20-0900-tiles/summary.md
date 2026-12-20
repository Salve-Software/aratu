- **date:** 2026-12-20 09:00 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** bfd9f56
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **runs repeated after a disturbance:** 1
- **frames per run:** 600
- **repetitions:** 3, in forward and reverse order, after one warm-up run per arm; the table shows the median

### `flip`, 180 elements (8 changing per frame)

| Measure | aratu | aratu-metal | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 104 | 107 | 146 | 119 |
| Frames per second | 119.5 | 119.1 | 119.3 | 119.9 |
| Frame interval p99, ms | 8.42 | 9.15 | 8.43 | 8.37 |
| Late frames | 1 | 3 | 1 | 0 |
| Main-thread work p50, µs | 227 | 230 | 514 | 345 |
| Main-thread work p99, µs | 393 | 381 | 846 | 734 |
| Process CPU, s | 0.54 | 0.62 | 0.98 | 0.36 |
| WindowServer CPU, s | 2.34 | 2.28 | 2.25 | 2.27 |
| Peak memory, MB | 96 | 90 | 142 | 17 |

### `flip`, 1,800 elements (8 changing per frame)

| Measure | aratu | aratu-metal | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 113 | 110 | 155 | 116 |
| Frames per second | 119.3 | 118.6 | 119.2 | 119.9 |
| Frame interval p99, ms | 8.52 | 9.94 | 8.58 | 8.41 |
| Late frames | 1 | 4 | 2 | 0 |
| Main-thread work p50, µs | 280 | 270 | 634 | 726 |
| Main-thread work p99, µs | 515 | 422 | 848 | 1532 |
| Process CPU, s | 0.55 | 0.64 | 1.05 | 0.59 |
| WindowServer CPU, s | 2.33 | 2.31 | 2.42 | 2.20 |
| Peak memory, MB | 99 | 94 | 145 | 18 |
