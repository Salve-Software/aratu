- **date:** 2026-12-19 22:39 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** Battery Power
- **commit:** 458e82f
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **frames per run:** 600
- **repetitions:** 2, in forward and reverse order; the table shows the median

### `pan`, 1,000 quads (none moving per frame)

| Measure | aratu | appkit-layers |
| --- | ---: | ---: |
| Time to first frame, ms | 550 | 282 |
| Frames per second | 118.6 | 119.9 |
| Frame interval p99, ms | 9.20 | 8.36 |
| Late frames | 2 | 0 |
| Main-thread work p50, µs | 388 | 304 |
| Main-thread work p99, µs | 636 | 463 |
| Process CPU, s | 0.93 | 0.34 |
| WindowServer CPU, s | 2.45 | 2.38 |
| Peak memory, MB | 178 | 17 |

### `pan`, 10,000 quads (none moving per frame)

| Measure | aratu | appkit-layers |
| --- | ---: | ---: |
| Time to first frame, ms | 126 | 152 |
| Frames per second | 119.6 | 119.7 |
| Frame interval p99, ms | 9.04 | 8.36 |
| Late frames | 2 | 2 |
| Main-thread work p50, µs | 378 | 1932 |
| Main-thread work p99, µs | 614 | 2504 |
| Process CPU, s | 0.82 | 1.29 |
| WindowServer CPU, s | 2.29 | 3.40 |
| Peak memory, MB | 175 | 26 |

### `pan`, 100,000 quads (none moving per frame)

| Measure | aratu | appkit-layers |
| --- | ---: | ---: |
| Time to first frame, ms | 157 | 609 |
| Frames per second | 119.5 | 116.2 |
| Frame interval p99, ms | 8.98 | 12.07 |
| Late frames | 1 | 6 |
| Main-thread work p50, µs | 394 | 6701 |
| Main-thread work p99, µs | 606 | 8591 |
| Process CPU, s | 0.86 | 4.92 |
| WindowServer CPU, s | 2.38 | 7.18 |
| Peak memory, MB | 184 | 148 |

### `churn`, 1,000 quads (1,000 moving per frame)

| Measure | aratu | appkit-layers |
| --- | ---: | ---: |
| Time to first frame, ms | 136 | 130 |
| Frames per second | 119.7 | 119.9 |
| Frame interval p99, ms | 9.02 | 8.36 |
| Late frames | 1 | 0 |
| Main-thread work p50, µs | 432 | 999 |
| Main-thread work p99, µs | 694 | 1191 |
| Process CPU, s | 0.89 | 0.64 |
| WindowServer CPU, s | 2.33 | 2.62 |
| Peak memory, MB | 172 | 17 |

### `churn`, 10,000 quads (1,000 moving per frame)

| Measure | aratu | appkit-layers |
| --- | ---: | ---: |
| Time to first frame, ms | 145 | 156 |
| Frames per second | 119.5 | 119.0 |
| Frame interval p99, ms | 9.02 | 8.50 |
| Late frames | 2 | 3 |
| Main-thread work p50, µs | 468 | 2524 |
| Main-thread work p99, µs | 753 | 3110 |
| Process CPU, s | 0.90 | 1.60 |
| WindowServer CPU, s | 2.35 | 3.97 |
| Peak memory, MB | 176 | 27 |

### `churn`, 100,000 quads (1,000 moving per frame)

| Measure | aratu | appkit-layers |
| --- | ---: | ---: |
| Time to first frame, ms | 155 | 605 |
| Frames per second | 119.4 | 107.1 |
| Frame interval p99, ms | 8.99 | 20.88 |
| Late frames | 2 | 67 |
| Main-thread work p50, µs | 493 | 7557 |
| Main-thread work p99, µs | 786 | 19801 |
| Process CPU, s | 0.96 | 6.21 |
| WindowServer CPU, s | 2.32 | 9.08 |
| Peak memory, MB | 181 | 148 |
