- **date:** 2026-12-20 09:22 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** fccf133
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **runs repeated after a disturbance:** 4
- **frames per run:** 600
- **repetitions:** 3, in forward and reverse order, after one warm-up run per arm; the table shows the median

### `pan`, 1,000 elements (none changing per frame)

| Measure | aratu | aratu-metal | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 117 | 105 | 148 | 116 |
| Frames per second | 118.9 | 119.2 | 119.6 | 119.6 |
| Frame interval p99, ms | 8.62 | 8.96 | 8.67 | 8.36 |
| Late frames | 3 | 3 | 1 | 2 |
| Main-thread work p50, µs | 137 | 126 | 420 | 271 |
| Main-thread work p99, µs | 223 | 198 | 598 | 505 |
| Process CPU, s | 0.49 | 0.55 | 0.94 | 0.32 |
| WindowServer CPU, s | 2.34 | 2.40 | 2.44 | 2.26 |
| Peak memory, MB | 124 | 109 | 170 | 17 |

### `pan`, 10,000 elements (none changing per frame)

| Measure | aratu | aratu-metal | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 112 | 105 | 163 | 159 |
| Frames per second | 119.1 | 119.2 | 119.2 | 119.1 |
| Frame interval p99, ms | 8.49 | 8.99 | 8.94 | 8.38 |
| Late frames | 2 | 2 | 1 | 3 |
| Main-thread work p50, µs | 113 | 125 | 398 | 1872 |
| Main-thread work p99, µs | 213 | 192 | 642 | 2296 |
| Process CPU, s | 0.46 | 0.55 | 0.89 | 1.24 |
| WindowServer CPU, s | 2.30 | 2.31 | 2.32 | 3.25 |
| Peak memory, MB | 125 | 110 | 173 | 27 |

### `pan`, 100,000 elements (none changing per frame)

| Measure | aratu | aratu-metal | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 140 | 150 | 182 | 640 |
| Frames per second | 119.1 | 118.7 | 119.0 | 113.4 |
| Frame interval p99, ms | 8.54 | 9.79 | 9.61 | 13.95 |
| Late frames | 2 | 3 | 3 | 9 |
| Main-thread work p50, µs | 140 | 142 | 431 | 6986 |
| Main-thread work p99, µs | 220 | 210 | 655 | 11252 |
| Process CPU, s | 0.52 | 0.62 | 1.01 | 5.27 |
| WindowServer CPU, s | 2.38 | 2.40 | 2.44 | 7.51 |
| Peak memory, MB | 135 | 120 | 183 | 149 |
