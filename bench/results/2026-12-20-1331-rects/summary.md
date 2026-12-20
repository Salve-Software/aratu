- **date:** 2026-12-20 13:31 -0300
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

### `churn`, 1,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 122 | 115 | 141 | 135 |
| Frames per second | 119.2 | 118.8 | 119.4 | 119.9 |
| Frame interval p99, ms | 8.47 | 8.47 | 8.46 | 8.36 |
| Late frames | 2 | 2 | 1 | 0 |
| Main-thread work p50, µs | 164 | 167 | 475 | 740 |
| Main-thread work p99, µs | 258 | 259 | 655 | 1203 |
| Process CPU, s | 0.53 | 0.52 | 1.00 | 0.63 |
| WindowServer CPU, s | 2.38 | 2.37 | 2.54 | 2.58 |
| Peak memory, MB | 132 | 131 | 170 | 17 |

### `churn`, 10,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 113 | 117 | 150 | 179 |
| Frames per second | 119.0 | 118.8 | 119.1 | 119.7 |
| Frame interval p99, ms | 8.47 | 8.48 | 9.13 | 8.37 |
| Late frames | 1 | 2 | 1 | 1 |
| Main-thread work p50, µs | 163 | 166 | 550 | 2589 |
| Main-thread work p99, µs | 250 | 262 | 747 | 3083 |
| Process CPU, s | 0.53 | 0.54 | 1.08 | 1.61 |
| WindowServer CPU, s | 2.40 | 2.37 | 2.46 | 3.48 |
| Peak memory, MB | 128 | 125 | 171 | 27 |

### `churn`, 100,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 126 | 122 | 174 | 728 |
| Frames per second | 118.8 | 118.9 | 118.8 | 106.9 |
| Frame interval p99, ms | 8.49 | 8.45 | 8.93 | 24.98 |
| Late frames | 2 | 1 | 2 | 49 |
| Main-thread work p50, µs | 166 | 160 | 564 | 7160 |
| Main-thread work p99, µs | 254 | 258 | 749 | 20798 |
| Process CPU, s | 0.55 | 0.53 | 1.11 | 4.98 |
| WindowServer CPU, s | 2.36 | 2.40 | 2.50 | 7.58 |
| Peak memory, MB | 141 | 135 | 180 | 148 |
