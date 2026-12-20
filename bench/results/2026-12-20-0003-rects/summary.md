- **date:** 2026-12-20 00:03 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** Battery Power
- **commit:** 553f71e
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **frames per run:** 600
- **repetitions:** 2, in forward and reverse order, after one warm-up run per arm; the table shows the median

### `pan`, 1,000 elements (none changing per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 97 | 169 | 118 |
| Frames per second | 119.3 | 119.4 | 119.8 |
| Frame interval p99, ms | 9.09 | 9.01 | 8.36 |
| Late frames | 2 | 2 | 1 |
| Main-thread work p50, µs | 146 | 397 | 279 |
| Main-thread work p99, µs | 218 | 630 | 489 |
| Process CPU, s | 0.53 | 0.86 | 0.32 |
| WindowServer CPU, s | 2.38 | 2.31 | 2.26 |
| Peak memory, MB | 109 | 173 | 17 |

### `pan`, 10,000 elements (none changing per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 101 | 142 | 162 |
| Frames per second | 119.2 | 119.5 | 119.1 |
| Frame interval p99, ms | 9.09 | 9.11 | 10.56 |
| Late frames | 2 | 1 | 6 |
| Main-thread work p50, µs | 131 | 385 | 1956 |
| Main-thread work p99, µs | 217 | 616 | 2567 |
| Process CPU, s | 0.52 | 0.84 | 1.30 |
| WindowServer CPU, s | 2.36 | 2.31 | 3.57 |
| Peak memory, MB | 110 | 171 | 27 |

### `pan`, 100,000 elements (none changing per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 111 | 162 | 607 |
| Frames per second | 119.1 | 119.4 | 116.0 |
| Frame interval p99, ms | 9.09 | 8.97 | 13.21 |
| Late frames | 2 | 2 | 8 |
| Main-thread work p50, µs | 128 | 396 | 6443 |
| Main-thread work p99, µs | 213 | 621 | 8816 |
| Process CPU, s | 0.52 | 0.88 | 4.63 |
| WindowServer CPU, s | 2.39 | 2.37 | 7.09 |
| Peak memory, MB | 119 | 185 | 148 |

### `churn`, 1,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 129 | 142 | 145 |
| Frames per second | 119.2 | 119.6 | 119.8 |
| Frame interval p99, ms | 9.01 | 9.02 | 8.37 |
| Late frames | 2 | 1 | 2 |
| Main-thread work p50, µs | 143 | 414 | 758 |
| Main-thread work p99, µs | 248 | 670 | 1472 |
| Process CPU, s | 0.53 | 0.84 | 0.63 |
| WindowServer CPU, s | 2.39 | 2.35 | 2.61 |
| Peak memory, MB | 109 | 171 | 17 |

### `churn`, 10,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 120 | 130 | 171 |
| Frames per second | 119.4 | 119.5 | 119.7 |
| Frame interval p99, ms | 9.04 | 9.08 | 8.51 |
| Late frames | 2 | 1 | 2 |
| Main-thread work p50, µs | 142 | 471 | 2365 |
| Main-thread work p99, µs | 242 | 755 | 3125 |
| Process CPU, s | 0.54 | 0.90 | 1.53 |
| WindowServer CPU, s | 2.32 | 2.34 | 3.88 |
| Peak memory, MB | 114 | 173 | 27 |

### `churn`, 100,000 elements (1,000 changing per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 117 | 165 | 673 |
| Frames per second | 119.1 | 119.2 | 107.2 |
| Frame interval p99, ms | 9.00 | 9.11 | 21.83 |
| Late frames | 2 | 2 | 56 |
| Main-thread work p50, µs | 143 | 494 | 7160 |
| Main-thread work p99, µs | 234 | 802 | 20841 |
| Process CPU, s | 0.54 | 0.98 | 5.02 |
| WindowServer CPU, s | 2.37 | 2.39 | 7.74 |
| Peak memory, MB | 120 | 182 | 148 |
