# Reusing virtual row recycling buffers

Apple M4, macOS 26.6.2, Rust 1.95.0, 2026-12-20, ship profile. Compare `24bc8c9` with
`b9d8064`. Save the before build as `/tmp/aratu-list-before-recycling` and build the new one at
`target/ship/list`. Both arms measure alternating 64- and 96-point rows with an eight-point
gap and sixty points scrolled per frame.

```sh
caffeinate -di python3 bench/ab.py --frames 600 --reps 5 \
  'before-10k=/tmp/aratu-list-before-recycling --count 10000 --variation 32 --measure --speed 60 --auto --json' \
  'reused-10k=target/ship/list --count 10000 --variation 32 --measure --speed 60 --auto --json' \
  'before-100k=/tmp/aratu-list-before-recycling --count 100000 --variation 32 --measure --speed 60 --auto --json' \
  'reused-100k=target/ship/list --count 100000 --variation 32 --measure --speed 60 --auto --json'
```

Median and full range over five repetitions in alternating order.

| Rows | Variant | CPU/frame, µs | Main work p99, µs | Frame interval p99, ms | Peak, MB |
| ---: | --- | ---: | ---: | ---: | ---: |
| 10,000 | Before | 493 (461–504) | 708 (663–743) | 8.55 (8.51–8.71) | 19 (19–20) |
| 10,000 | Reused | 481 (424–535) | 716 (669–771) | 8.56 (8.51–8.58) | 19 (19–19) |
| 100,000 | Before | 503 (433–600) | 728 (715–790) | 8.47 (8.44–8.54) | 20 (20–21) |
| 100,000 | Reused | 478 (453–498) | 715 (675–789) | 8.50 (8.42–8.74) | 20 (20–20) |

The median CPU decreased by 12 µs at 10,000 rows and 25 µs at 100,000, with overlapping ranges.
Main-thread work p99 increased at 10,000 and decreased at 100,000. The buffers retain their
largest scrolling window so a steady recycle can reuse memory after the first frame that
needs it. Structural edits still allocate a temporary work queue.
