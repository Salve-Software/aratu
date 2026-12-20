- **date:** 2026-12-20 13:27 -0300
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

### `pan`, 1,000 elements (none changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 101 | 114 | 150 | 123 |
| Frames per second | 119.5 | 119.3 | 119.2 | 119.8 |
| Frame interval p99, ms | 8.44 | 8.45 | 8.85 | 8.36 |
| Late frames | 1 | 1 | 2 | 2 |
| Main-thread work p50, µs | 91 | 125 | 427 | 271 |
| Main-thread work p99, µs | 184 | 207 | 593 | 498 |
| Process CPU, s | 0.24 | 0.48 | 0.95 | 0.34 |
| WindowServer CPU, s | 1.94 | 2.41 | 2.43 | 2.21 |
| Peak memory, MB | 19 | 124 | 170 | 17 |

### `pan`, 10,000 elements (none changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 96 | 98 | 154 | 156 |
| Frames per second | 119.0 | 119.0 | 119.0 | 119.9 |
| Frame interval p99, ms | 8.44 | 8.45 | 8.81 | 8.41 |
| Late frames | 1 | 2 | 3 | 1 |
| Main-thread work p50, µs | 130 | 125 | 427 | 1874 |
| Main-thread work p99, µs | 238 | 242 | 569 | 2406 |
| Process CPU, s | 0.46 | 0.45 | 0.98 | 1.28 |
| WindowServer CPU, s | 2.33 | 2.29 | 2.42 | 3.13 |
| Peak memory, MB | 127 | 125 | 174 | 27 |

### `pan`, 100,000 elements (none changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 145 | 121 | 148 | 713 |
| Frames per second | 119.1 | 119.1 | 119.2 | 109.0 |
| Frame interval p99, ms | 8.51 | 8.44 | 9.10 | 11.77 |
| Late frames | 1 | 1 | 2 | 6 |
| Main-thread work p50, µs | 158 | 156 | 449 | 6610 |
| Main-thread work p99, µs | 236 | 224 | 633 | 8507 |
| Process CPU, s | 0.55 | 0.55 | 1.04 | 4.79 |
| WindowServer CPU, s | 2.37 | 2.38 | 2.43 | 7.20 |
| Peak memory, MB | 134 | 135 | 182 | 148 |
