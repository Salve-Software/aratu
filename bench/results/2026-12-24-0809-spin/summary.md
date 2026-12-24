- **date:** 2026-12-24 08:09 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** f868242
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **runs repeated after a disturbance:** 0
- **frames per run:** 600
- **repetitions:** 2, in forward and reverse order, after one warm-up run per arm; the table shows the median

### `spin`, 180 tiles, all turning

| Measure | aratu | aratu-metal | appkit-tiles |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 93 | 94 | 116 |
| Frames per second | 119.5 | 119.6 | 119.9 |
| Frame interval p99, ms | 8.36 | 8.82 | 8.35 |
| Late frames | 1 | 2 | 0 |
| Main-thread work p50, µs | 513 | 366 | 367 |
| Main-thread work p99, µs | 656 | 486 | 627 |
| Process CPU, s | 0.44 | 0.64 | 0.36 |
| WindowServer CPU, s | 2.62 | 2.42 | 2.60 |
| Peak memory, MB | 19 | 95 | 17 |

### `spin`, 1,800 tiles, all turning

| Measure | aratu | aratu-metal | appkit-tiles |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 93 | 102 | 117 |
| Frames per second | 119.5 | 119.5 | 119.9 |
| Frame interval p99, ms | 8.36 | 8.71 | 8.36 |
| Late frames | 1 | 2 | 0 |
| Main-thread work p50, µs | 1654 | 1768 | 2234 |
| Main-thread work p99, µs | 2000 | 2317 | 2826 |
| Process CPU, s | 1.22 | 1.40 | 1.42 |
| WindowServer CPU, s | 2.51 | 2.46 | 3.08 |
| Peak memory, MB | 106 | 101 | 20 |
