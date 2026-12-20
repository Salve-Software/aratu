- **date:** 2026-12-19 23:27 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** Battery Power
- **commit:** 62079d2
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **frames per run:** 600
- **repetitions:** 2, in forward and reverse order; the table shows the median

### `flip`, 180 elements (8 changing per frame)

| Measure | aratu | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 357 | 208 | 232 |
| Frames per second | 119.0 | 119.2 | 119.9 |
| Frame interval p99, ms | 9.09 | 9.14 | 8.37 |
| Late frames | 2 | 2 | 0 |
| Main-thread work p50, µs | 373 | 639 | 431 |
| Main-thread work p99, µs | 595 | 1062 | 746 |
| Process CPU, s | 0.69 | 1.06 | 0.41 |
| WindowServer CPU, s | 2.42 | 2.35 | 2.40 |
| Peak memory, MB | 90 | 143 | 17 |

### `flip`, 1,800 elements (8 changing per frame)

| Measure | aratu | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 159 | 211 | 140 |
| Frames per second | 119.1 | 118.9 | 119.8 |
| Frame interval p99, ms | 9.05 | 9.13 | 8.38 |
| Late frames | 2 | 2 | 2 |
| Main-thread work p50, µs | 1801 | 1934 | 691 |
| Main-thread work p99, µs | 3443 | 3547 | 1374 |
| Process CPU, s | 1.50 | 1.75 | 0.57 |
| WindowServer CPU, s | 2.37 | 2.34 | 2.30 |
| Peak memory, MB | 94 | 148 | 18 |
