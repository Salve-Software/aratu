- **date:** 2026-12-20 09:17 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** fccf133
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **runs repeated after a disturbance:** 0
- **frames per run:** 600
- **repetitions:** 2, in forward and reverse order, after one warm-up run per arm; the table shows the median

### `churn`, 1,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-metal | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 94 | 105 | 143 | 129 |
| Frames per second | 119.3 | 119.4 | 119.4 | 119.7 |
| Frame interval p99, ms | 8.51 | 9.29 | 8.61 | 8.36 |
| Late frames | 2 | 1 | 2 | 2 |
| Main-thread work p50, µs | 134 | 146 | 458 | 708 |
| Main-thread work p99, µs | 244 | 212 | 687 | 1162 |
| Process CPU, s | 0.46 | 0.58 | 0.98 | 0.63 |
| WindowServer CPU, s | 2.37 | 2.43 | 2.44 | 2.63 |
| Peak memory, MB | 124 | 109 | 174 | 17 |

### `churn`, 10,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-metal | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 108 | 117 | 128 | 157 |
| Frames per second | 119.3 | 119.4 | 119.4 | 119.4 |
| Frame interval p99, ms | 8.58 | 8.87 | 8.53 | 8.46 |
| Late frames | 2 | 2 | 1 | 2 |
| Main-thread work p50, µs | 142 | 146 | 523 | 2331 |
| Main-thread work p99, µs | 261 | 221 | 787 | 3113 |
| Process CPU, s | 0.48 | 0.60 | 1.01 | 1.50 |
| WindowServer CPU, s | 2.34 | 2.45 | 2.46 | 3.73 |
| Peak memory, MB | 126 | 114 | 172 | 27 |

### `churn`, 100,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-metal | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 106 | 128 | 185 | 700 |
| Frames per second | 119.5 | 119.1 | 119.4 | 105.4 |
| Frame interval p99, ms | 8.48 | 9.07 | 8.85 | 21.84 |
| Late frames | 1 | 2 | 2 | 46 |
| Main-thread work p50, µs | 147 | 153 | 549 | 7232 |
| Main-thread work p99, µs | 266 | 242 | 737 | 20930 |
| Process CPU, s | 0.50 | 0.61 | 1.09 | 4.97 |
| WindowServer CPU, s | 2.40 | 2.40 | 2.48 | 7.58 |
| Peak memory, MB | 138 | 120 | 184 | 148 |
