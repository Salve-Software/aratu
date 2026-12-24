- **date:** 2026-12-24 04:33 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** 2bdc5ad
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **runs repeated after a disturbance:** 12
- **frames per run:** 600
- **repetitions:** 3, in forward and reverse order, after one warm-up run per arm; the table shows the median

### `scroll`, 200 paragraphs (12 points scrolled per frame)

| Measure | aratu | appkit-labels | aratu-whole | appkit-text |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 89 | 142 | 90 | 125 |
| Frames per second | 119.4 | 119.2 | 119.5 | 119.5 |
| Frame interval p99, ms | 8.40 | 8.40 | 8.40 | 8.40 |
| Late frames | 2 | 5 | 3 | 3 |
| Main-thread work p50, µs | 134 | 3181 | 127 | 2748 |
| Main-thread work p99, µs | 702 | 3902 | 650 | 3810 |
| Process CPU, s | 0.26 | 2.05 | 0.25 | 1.78 |
| WindowServer CPU, s | 1.90 | 2.52 | 1.93 | 2.50 |
| Peak memory, MB | 27 | 91 | 26 | 95 |

### `scroll`, 2,000 paragraphs (12 points scrolled per frame)

| Measure | aratu | appkit-labels | aratu-whole | appkit-text |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 97 | 330 | 90 | 129 |
| Frames per second | 119.5 | 64.0 | 119.5 | 119.4 |
| Frame interval p99, ms | 8.36 | 16.75 | 8.38 | 8.40 |
| Late frames | 2 | 3 | 2 | 3 |
| Main-thread work p50, µs | 110 | 14907 | 138 | 2851 |
| Main-thread work p99, µs | 511 | 15659 | 706 | 4082 |
| Process CPU, s | 0.26 | 16.96 | 0.28 | 1.82 |
| WindowServer CPU, s | 2.19 | 4.10 | 2.45 | 2.51 |
| Peak memory, MB | 34 | 129 | 30 | 99 |

### `fling`, 200 paragraphs (60 points scrolled per frame)

| Measure | aratu | appkit-labels | aratu-whole | appkit-text |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 90 | 143 | 100 | 124 |
| Frames per second | 119.5 | 119.1 | 119.2 | 119.5 |
| Frame interval p99, ms | 8.38 | 8.40 | 8.38 | 8.39 |
| Late frames | 2 | 5 | 3 | 3 |
| Main-thread work p50, µs | 184 | 3266 | 175 | 3122 |
| Main-thread work p99, µs | 916 | 3852 | 793 | 4718 |
| Process CPU, s | 0.39 | 2.08 | 0.38 | 2.06 |
| WindowServer CPU, s | 2.44 | 2.45 | 2.45 | 2.50 |
| Peak memory, MB | 28 | 91 | 26 | 99 |

### `fling`, 2,000 paragraphs (60 points scrolled per frame)

| Measure | aratu | appkit-labels | aratu-whole | appkit-text |
| --- | ---: | ---: | ---: | ---: |
| Time to first frame, ms | 94 | 331 | 90 | 128 |
| Frames per second | 119.6 | 61.6 | 119.5 | 119.4 |
| Frame interval p99, ms | 8.37 | 17.33 | 8.40 | 8.40 |
| Late frames | 2 | 1 | 1 | 3 |
| Main-thread work p50, µs | 174 | 15129 | 171 | 2988 |
| Main-thread work p99, µs | 1755 | 16092 | 1566 | 4700 |
| Process CPU, s | 0.41 | 12.71 | 0.37 | 1.88 |
| WindowServer CPU, s | 2.47 | 3.01 | 2.48 | 2.49 |
| Peak memory, MB | 35 | 131 | 30 | 102 |
