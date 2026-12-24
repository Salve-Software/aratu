- **date:** 2026-12-24 04:44 -0300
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

### `pan`, 1,000 elements (none changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 92 | 102 | 116 | 122 |
| Frames per second | 119.6 | 119.6 | 119.8 | 119.9 |
| Frame interval p99, ms | 8.36 | 8.36 | 8.86 | 8.35 |
| Late frames | 1 | 1 | 1 | 1 |
| Main-thread work p50, µs | 83 | 121 | 352 | 224 |
| Main-thread work p99, µs | 165 | 155 | 460 | 384 |
| Process CPU, s | 0.20 | 0.40 | 0.75 | 0.27 |
| WindowServer CPU, s | 2.01 | 2.35 | 2.03 | 2.26 |
| Peak memory, MB | 18 | 124 | 175 | 17 |

### `pan`, 10,000 elements (none changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 90 | 99 | 107 | 146 |
| Frames per second | 119.6 | 119.6 | 119.7 | 120.0 |
| Frame interval p99, ms | 8.39 | 8.36 | 8.88 | 8.35 |
| Late frames | 1 | 1 | 2 | 0 |
| Main-thread work p50, µs | 118 | 117 | 367 | 1629 |
| Main-thread work p99, µs | 172 | 166 | 483 | 2062 |
| Process CPU, s | 0.39 | 0.40 | 0.78 | 1.13 |
| WindowServer CPU, s | 2.30 | 2.32 | 2.25 | 2.99 |
| Peak memory, MB | 125 | 125 | 175 | 27 |

### `pan`, 100,000 elements (none changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 100 | 99 | 116 | 612 |
| Frames per second | 119.4 | 119.4 | 119.7 | 113.3 |
| Frame interval p99, ms | 8.38 | 8.41 | 8.70 | 12.95 |
| Late frames | 2 | 2 | 2 | 8 |
| Main-thread work p50, µs | 114 | 114 | 400 | 6160 |
| Main-thread work p99, µs | 184 | 180 | 535 | 7866 |
| Process CPU, s | 0.39 | 0.38 | 0.90 | 4.40 |
| WindowServer CPU, s | 2.30 | 2.23 | 2.42 | 6.81 |
| Peak memory, MB | 138 | 139 | 189 | 148 |

### `churn`, 1,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 89 | 97 | 103 | 114 |
| Frames per second | 119.5 | 119.5 | 119.9 | 120.0 |
| Frame interval p99, ms | 8.37 | 8.41 | 8.90 | 8.36 |
| Late frames | 2 | 1 | 2 | 0 |
| Main-thread work p50, µs | 141 | 137 | 467 | 1019 |
| Main-thread work p99, µs | 274 | 268 | 652 | 1154 |
| Process CPU, s | 0.41 | 0.41 | 0.92 | 0.64 |
| WindowServer CPU, s | 2.38 | 2.37 | 2.37 | 2.67 |
| Peak memory, MB | 124 | 124 | 177 | 17 |

### `churn`, 10,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 94 | 92 | 106 | 141 |
| Frames per second | 119.5 | 119.6 | 119.8 | 119.9 |
| Frame interval p99, ms | 8.40 | 8.39 | 8.76 | 8.37 |
| Late frames | 2 | 1 | 2 | 0 |
| Main-thread work p50, µs | 171 | 159 | 530 | 2425 |
| Main-thread work p99, µs | 307 | 251 | 699 | 2885 |
| Process CPU, s | 0.43 | 0.41 | 0.97 | 1.57 |
| WindowServer CPU, s | 2.35 | 2.35 | 2.41 | 3.43 |
| Peak memory, MB | 125 | 125 | 177 | 27 |

### `churn`, 100,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-surface | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 95 | 98 | 114 | 550 |
| Frames per second | 119.4 | 119.6 | 119.8 | 110.2 |
| Frame interval p99, ms | 8.40 | 8.41 | 8.75 | 17.32 |
| Late frames | 1 | 1 | 1 | 46 |
| Main-thread work p50, µs | 298 | 168 | 542 | 7152 |
| Main-thread work p99, µs | 638 | 272 | 710 | 15706 |
| Process CPU, s | 0.52 | 0.43 | 0.99 | 4.74 |
| WindowServer CPU, s | 2.34 | 2.28 | 2.42 | 7.27 |
| Peak memory, MB | 138 | 142 | 193 | 148 |
