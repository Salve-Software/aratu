- **date:** 2026-12-24 04:38 -0300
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

### `flip`, 180 elements (8 changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 88 | 92 | 108 | 111 |
| Frames per second | 119.3 | 119.6 | 119.8 | 119.8 |
| Frame interval p99, ms | 8.40 | 8.38 | 8.85 | 8.37 |
| Late frames | 2 | 2 | 1 | 2 |
| Main-thread work p50, µs | 314 | 216 | 479 | 532 |
| Main-thread work p99, µs | 794 | 288 | 668 | 714 |
| Process CPU, s | 0.34 | 0.49 | 0.91 | 0.41 |
| WindowServer CPU, s | 2.48 | 2.47 | 2.39 | 2.46 |
| Peak memory, MB | 18 | 95 | 142 | 17 |

### `flip`, 1,800 elements (8 changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 91 | 96 | 110 | 119 |
| Frames per second | 119.4 | 119.3 | 119.8 | 119.8 |
| Frame interval p99, ms | 8.38 | 8.39 | 8.79 | 8.39 |
| Late frames | 2 | 2 | 2 | 1 |
| Main-thread work p50, µs | 374 | 310 | 606 | 712 |
| Main-thread work p99, µs | 1172 | 405 | 836 | 1345 |
| Process CPU, s | 0.38 | 0.54 | 0.97 | 0.56 |
| WindowServer CPU, s | 2.39 | 2.51 | 2.37 | 2.38 |
| Peak memory, MB | 21 | 98 | 145 | 18 |
