- **date:** 2026-12-20 20:53 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** e589f66
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **runs repeated after a disturbance:** 0
- **frames per run:** 600
- **repetitions:** 3, in forward and reverse order, after one warm-up run per arm; the table shows the median

### `spin`, 180 tiles, all turning

| Measure | aratu | aratu-metal | appkit-tiles |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 121 | 134 | 152 |
| Frames per second | 119.2 | 119.3 | 119.9 |
| Frame interval p99, ms | 8.56 | 9.40 | 8.80 |
| Late frames | 2 | 1 | 1 |
| Main-thread work p50, µs | 683 | 393 | 366 |
| Main-thread work p99, µs | 1299 | 698 | 852 |
| Process CPU, s | 0.62 | 0.91 | 0.42 |
| WindowServer CPU, s | 2.53 | 2.43 | 2.54 |
| Peak memory, MB | 20 | 91 | 17 |

### `spin`, 1,800 tiles, all turning

| Measure | aratu | aratu-metal | appkit-tiles |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 138 | 146 | 156 |
| Frames per second | 118.1 | 119.0 | 119.9 |
| Frame interval p99, ms | 8.90 | 9.39 | 8.60 |
| Late frames | 2 | 2 | 1 |
| Main-thread work p50, µs | 1142 | 1151 | 2098 |
| Main-thread work p99, µs | 3098 | 3119 | 3235 |
| Process CPU, s | 1.46 | 1.56 | 1.38 |
| WindowServer CPU, s | 2.54 | 2.44 | 2.92 |
| Peak memory, MB | 123 | 105 | 20 |
