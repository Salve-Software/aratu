- **date:** 2026-12-19 22:54 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** Battery Power
- **commit:** ec5db40
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **frames per run:** 600
- **repetitions:** 2, in forward and reverse order; the table shows the median

### `pan`, 1,000 quads (none moving per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 264 | 158 | 279 |
| Frames per second | 118.7 | 119.6 | 120.0 |
| Frame interval p99, ms | 9.00 | 9.01 | 8.36 |
| Late frames | 2 | 1 | 1 |
| Main-thread work p50, µs | 127 | 392 | 285 |
| Main-thread work p99, µs | 218 | 585 | 468 |
| Process CPU, s | 0.52 | 0.84 | 0.33 |
| WindowServer CPU, s | 2.38 | 2.36 | 2.35 |
| Peak memory, MB | 109 | 175 | 17 |

### `pan`, 10,000 quads (none moving per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 108 | 136 | 152 |
| Frames per second | 119.2 | 119.5 | 119.2 |
| Frame interval p99, ms | 9.09 | 9.05 | 8.46 |
| Late frames | 2 | 1 | 2 |
| Main-thread work p50, µs | 126 | 389 | 1899 |
| Main-thread work p99, µs | 211 | 635 | 2444 |
| Process CPU, s | 0.50 | 0.85 | 1.25 |
| WindowServer CPU, s | 2.35 | 2.33 | 3.38 |
| Peak memory, MB | 110 | 171 | 27 |

### `pan`, 100,000 quads (none moving per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 124 | 153 | 669 |
| Frames per second | 118.9 | 119.5 | 116.9 |
| Frame interval p99, ms | 9.03 | 9.16 | 11.43 |
| Late frames | 3 | 2 | 6 |
| Main-thread work p50, µs | 129 | 408 | 6607 |
| Main-thread work p99, µs | 211 | 628 | 8305 |
| Process CPU, s | 0.52 | 0.90 | 4.71 |
| WindowServer CPU, s | 2.42 | 2.35 | 6.96 |
| Peak memory, MB | 119 | 182 | 148 |

### `churn`, 1,000 quads (1,000 moving per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 104 | 148 | 138 |
| Frames per second | 119.3 | 119.4 | 119.9 |
| Frame interval p99, ms | 9.07 | 9.11 | 8.36 |
| Late frames | 2 | 2 | 2 |
| Main-thread work p50, µs | 143 | 438 | 997 |
| Main-thread work p99, µs | 251 | 729 | 1212 |
| Process CPU, s | 0.50 | 0.90 | 0.64 |
| WindowServer CPU, s | 2.33 | 2.35 | 2.61 |
| Peak memory, MB | 109 | 175 | 17 |

### `churn`, 10,000 quads (1,000 moving per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 103 | 140 | 158 |
| Frames per second | 119.4 | 119.5 | 119.7 |
| Frame interval p99, ms | 9.06 | 9.06 | 8.53 |
| Late frames | 1 | 1 | 2 |
| Main-thread work p50, µs | 144 | 475 | 2393 |
| Main-thread work p99, µs | 258 | 764 | 3108 |
| Process CPU, s | 0.51 | 0.91 | 1.51 |
| WindowServer CPU, s | 2.37 | 2.33 | 3.83 |
| Peak memory, MB | 110 | 176 | 26 |

### `churn`, 100,000 quads (1,000 moving per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 117 | 159 | 597 |
| Frames per second | 118.9 | 119.1 | 108.1 |
| Frame interval p99, ms | 9.07 | 8.99 | 20.23 |
| Late frames | 2 | 2 | 48 |
| Main-thread work p50, µs | 147 | 484 | 7470 |
| Main-thread work p99, µs | 242 | 761 | 17847 |
| Process CPU, s | 0.53 | 0.94 | 5.38 |
| WindowServer CPU, s | 2.42 | 2.38 | 7.98 |
| Peak memory, MB | 119 | 185 | 148 |
