- **date:** 2026-12-20 13:24 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** f553f56
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **runs repeated after a disturbance:** 0
- **frames per run:** 600
- **repetitions:** 3, in forward and reverse order, after one warm-up run per arm; the table shows the median

### `flip`, 180 elements (8 changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 100 | 106 | 152 | 122 |
| Frames per second | 119.6 | 119.0 | 119.0 | 119.8 |
| Frame interval p99, ms | 8.45 | 8.44 | 9.00 | 8.36 |
| Late frames | 1 | 2 | 2 | 1 |
| Main-thread work p50, µs | 312 | 235 | 554 | 404 |
| Main-thread work p99, µs | 551 | 384 | 800 | 735 |
| Process CPU, s | 0.36 | 0.52 | 1.07 | 0.38 |
| WindowServer CPU, s | 2.43 | 2.52 | 2.37 | 2.47 |
| Peak memory, MB | 27 | 96 | 142 | 17 |

### `flip`, 1,800 elements (8 changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 105 | 105 | 167 | 122 |
| Frames per second | 119.0 | 119.2 | 119.4 | 119.9 |
| Frame interval p99, ms | 8.45 | 8.47 | 8.82 | 8.37 |
| Late frames | 1 | 1 | 1 | 1 |
| Main-thread work p50, µs | 387 | 285 | 670 | 592 |
| Main-thread work p99, µs | 805 | 466 | 968 | 1292 |
| Process CPU, s | 0.43 | 0.55 | 1.12 | 0.52 |
| WindowServer CPU, s | 2.28 | 2.52 | 2.36 | 2.36 |
| Peak memory, MB | 32 | 104 | 145 | 18 |
