# Scrolling with measured row heights

Apple M4, macOS 26.6.2, Rust 1.95.0, 2026-12-20, ship profile at `24bc8c9`.
Both arms use the adaptive backend and the same row components. Rows alternate between 64
and 96 points, with an eight-point gap and twelve points scrolled per frame. The indexed arm
supplies every height in advance. The measured arm starts at 80 points and learns the actual
height during layout.

```sh
cargo build --profile ship -p list
caffeinate -di python3 bench/ab.py --frames 600 --reps 5 \
  'indexed-10k=target/ship/list --count 10000 --variation 32 --auto --json' \
  'measured-10k=target/ship/list --count 10000 --variation 32 --measure --auto --json' \
  'indexed-100k=target/ship/list --count 100000 --variation 32 --auto --json' \
  'measured-100k=target/ship/list --count 100000 --variation 32 --measure --auto --json'
```

Median and full range over five repetitions. The harness alternates the order and
subtracts CPU in a two-frame run from CPU in a 602-frame run.

| Rows | Heights | CPU/frame, µs | Main work p99, µs | Frame interval p99, ms | Peak, MB |
| ---: | --- | ---: | ---: | ---: | ---: |
| 10,000 | Supplied | 321 (268–387) | 604 (578–633) | 8.53 (8.41–8.55) | 19 (19–19) |
| 10,000 | Measured | 323 (295–376) | 683 (541–703) | 8.47 (8.44–8.75) | 19 (19–20) |
| 100,000 | Supplied | 311 (240–377) | 616 (549–687) | 8.45 (8.43–8.56) | 20 (20–21) |
| 100,000 | Measured | 334 (294–393) | 627 (593–714) | 8.46 (8.44–8.64) | 20 (20–20) |

The median CPU difference is 2 µs at 10,000 rows and 23 µs at 100,000. The ranges overlap at
both sizes. Main-thread p99 rose in both median comparisons. This measures the cost within
Aratu on macOS.

The first 100,000-row comparison included a measured sample whose short run recorded 427 ms of
startup CPU, yielding an impossible −99 µs per frame after subtraction. The table uses a
separate five-repetition run of both 100,000-row arms with the retry logic from `dba6db0`.
