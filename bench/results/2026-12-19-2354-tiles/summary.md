- **date:** 2026-12-19 23:54 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** Battery Power
- **commit:** 0cff0d8
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **frames per run:** 600
- **repetitions:** 3, in forward and reverse order, after one warm-up run per arm; the table shows the median

### `flip`, 180 elements (8 changing per frame)

| Measure | aratu | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 105 | 151 | 134 |
| Frames per second | 119.3 | 119.4 | 119.8 |
| Frame interval p99, ms | 8.98 | 9.05 | 8.36 |
| Late frames | 2 | 1 | 1 |
| Main-thread work p50, µs | 245 | 505 | 400 |
| Main-thread work p99, µs | 361 | 819 | 703 |
| Process CPU, s | 0.54 | 0.90 | 0.38 |
| WindowServer CPU, s | 2.44 | 2.38 | 2.39 |
| Peak memory, MB | 90 | 142 | 17 |

### `flip`, 1,800 elements (8 changing per frame)

| Measure | aratu | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 121 | 162 | 135 |
| Frames per second | 119.3 | 119.4 | 119.9 |
| Frame interval p99, ms | 9.00 | 9.01 | 8.39 |
| Late frames | 1 | 1 | 1 |
| Main-thread work p50, µs | 336 | 652 | 735 |
| Main-thread work p99, µs | 527 | 1053 | 1463 |
| Process CPU, s | 0.61 | 1.00 | 0.58 |
| WindowServer CPU, s | 2.44 | 2.37 | 2.29 |
| Peak memory, MB | 94 | 145 | 18 |
