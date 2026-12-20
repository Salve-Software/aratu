# Sparse storage for measured row heights

Apple M4, macOS 26.6.2, Rust 1.95.0, 2026-12-20, ship profile, adaptive backend. All variants
measure the same alternating 64- and 96-point rows with an eight-point gap. Continuous scrolling
advances 12 points per frame. The jump workload advances 32,000 points per frame and recycles
the viewport at each new position.

Build `8fa72ce` and save the executable as `/tmp/aratu-list-dense-8f8b9a4`. Build
`dd955f0` and save it as `/tmp/aratu-list-sparse-lookups`. Build `ed25572` to
`target/ship/list`. Use `cargo build --profile ship -p list` at each revision.

```sh
caffeinate -di python3 bench/ab.py --frames 480 --reps 4 \
  'dense-10k=/tmp/aratu-list-dense-8f8b9a4 --count 10000 --variation 32 --measure --auto --json' \
  'compact-10k=target/ship/list --count 10000 --variation 32 --measure --auto --json' \
  'dense-1m=/tmp/aratu-list-dense-8f8b9a4 --count 1000000 --variation 32 --measure --auto --json' \
  'lookups-1m=/tmp/aratu-list-sparse-lookups --count 1000000 --variation 32 --measure --auto --json' \
  'compact-1m=target/ship/list --count 1000000 --variation 32 --measure --auto --json' \
  'dense-jump-10k=/tmp/aratu-list-dense-8f8b9a4 --count 10000 --variation 32 --measure --speed 32000 --auto --json' \
  'compact-jump-10k=target/ship/list --count 10000 --variation 32 --measure --speed 32000 --auto --json' \
  'dense-jump-1m=/tmp/aratu-list-dense-8f8b9a4 --count 1000000 --variation 32 --measure --speed 32000 --auto --json' \
  'compact-jump-1m=target/ship/list --count 1000000 --variation 32 --measure --speed 32000 --auto --json'
```

The dense variant uses one Fenwick array sized to the row count. The lookup variant uses a
tree of 64-row blocks sized to the logical count and avoids repeated prefix lookups during
layout. The compact variant sizes the tree to its corrections. The harness alternates run
order and subtracts CPU from a two-frame run from CPU in a 482-frame run.

## Results

Median and full range for process CPU and peak footprint over four repetitions.

| Rows | Workload | Index | CPU/frame, µs | Main work p99, µs | Frame interval p99, ms | Peak, MB |
| ---: | --- | --- | ---: | ---: | ---: | ---: |
| 10,000 | Continuous | Dense | 366 (357–384) | 726 | 8.72 | 19 (19–19) |
| 10,000 | Continuous | Compact | 352 (261–383) | 712 | 8.75 | 19 (19–20) |
| 1,000,000 | Continuous | Dense | 327 (284–370) | 697 | 8.69 | 27 (27–27) |
| 1,000,000 | Continuous | Sparse with shorter lookups | 360 (316–400) | 741 | 8.96 | 19 (19–20) |
| 1,000,000 | Continuous | Compact | 318 (242–349) | 728 | 8.67 | 19 (19–20) |
| 10,000 | Jumps | Dense | 1,091 (1,059–1,110) | 1,398 | 9.24 | 102 (97–102) |
| 10,000 | Jumps | Compact | 998 (750–1,129) | 1,455 | 8.68 | 100 (97–104) |
| 1,000,000 | Jumps | Dense | 1,113 (1,016–1,167) | 1,592 | 9.04 | 105 (105–110) |
| 1,000,000 | Jumps | Compact | 1,006 (909–1,066) | 1,502 | 10.87 | 100 (97–102) |

At one million rows the peak-footprint ranges were distinct in both workloads. The CPU ranges
overlapped at both sizes. The compact index ran the continuous workload at 318 µs median CPU
per frame, compared with 360 µs for shorter lookups alone. In the million-row jump workload,
the compact index had less main-thread work at p99, and its p99 frame interval was longer.

## Million-row jump rerun

Repeat only the two million-row jump variants with `--reps 6` and the same frame count.

| Index | CPU/frame, µs | Main work p99, µs | Frame interval p99, ms | Peak, MB |
| --- | ---: | ---: | ---: | ---: |
| Dense | 1,046 (1,009–1,126) | 1,502 (1,435–1,598) | 8.87 (8.76–9.04) | 108 (105–112) |
| Compact | 1,102 (879–1,154) | 1,531 (1,363–1,594) | 9.07 (8.73–9.54) | 97 (97–102) |

The second run confirmed the lower peak footprint in this workload. The median CPU difference
reversed direction and the frame-interval p99 gap fell from 1.83 to 0.20 ms. The CPU and timing
ranges overlap.

In separate jump runs, a ten-second `sample` trace at a one-millisecond interval on each
binary repeatedly showed flexbox layout, text shaping and node placement. These samples
identify where to investigate frame work next. Timing results above come from the runs
without sampling.

## Initial implementation

The first sparse version (`515c620`) reduced the median peak footprint for continuous scrolling
through a million-row list from 27 to 19 MB. Median process CPU increased from 325 to 358 µs
per frame, with overlapping ranges. In the jump workload the footprint went from 110 to
102 MB and CPU per frame from 1,085 to 1,096 µs. This round used the same settings and
order reversal and preceded the lookup and tree-span changes.
