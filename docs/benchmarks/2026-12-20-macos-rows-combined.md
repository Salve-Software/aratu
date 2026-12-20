# Mounted row edits after three changes

Apple M4, macOS 26.6.2 (25G83), Rust 1.95.0, 2026-12-20. The [row scenario](2026-12-20-macos-rows.md)
runs on the layers backend with the ship profile. Compare the instrumented baseline `4108590`
with `9096a7c`, including both [geometry changes](2026-12-20-macos-row-sync.md) and
[paragraph reuse](2026-12-20-macos-row-text.md). Neither variant runs the Swift arms.

Build the first revision and save its binary. Build the second in the same environment. Let
the machine settle, keep the display awake and run the comparison from the second revision.

```sh
cargo build --profile ship -p rows
mkdir -p bench/build bench/results
cp target/ship/rows bench/build/rows-before
# Build the second revision.
cargo build --profile ship -p rows
python3 bench/rows.py --before bench/build/rows-before --pairs 2
```

Each value is the median of four runs in alternating order per size and build. Each run
reports the median of five rounds. Work, update and sync are in milliseconds and their medians
are independent. Process CPU and peak footprint come from the external meter in `bench/run.py`.
[Raw records](../../bench/results/rows-combined-20261220.jsonl).

| Rows | Edit | Work before → after | Update before → after | Sync before → after |
| ---: | --- | ---: | ---: | ---: |
| 100 | remove | 0.730 → 0.744 | 0.167 → 0.145 | 0.529 → 0.570 |
| 100 | append | 12.108 → 12.163 | 4.397 → 3.436 | 8.520 → 9.681 |
| 100 | clear | 1.849 → 1.505 | 0.285 → 0.329 | 1.564 → 1.084 |
| 100 | replace | 7.861 → 6.630 | 3.582 → 3.134 | 3.748 → 2.828 |
| 100 | create | 7.138 → 6.169 | 3.993 → 3.984 | 2.417 → 1.862 |
| 100 | swap | 0.180 → 0.273 | 0.077 → 0.100 | 0.104 → 0.172 |
| 100 | update | 0.587 → 0.631 | 0.395 → 0.360 | 0.206 → 0.226 |
| 1000 | remove | 7.978 → 5.491 | 1.294 → 1.411 | 6.623 → 4.117 |
| 1000 | append | 73.276 → 66.482 | 25.531 → 19.900 | 43.277 → 44.407 |
| 1000 | clear | 9.422 → 5.936 | 1.214 → 1.212 | 8.111 → 4.642 |
| 1000 | replace | 34.805 → 33.508 | 17.666 → 16.339 | 15.875 → 13.641 |
| 1000 | create | 27.491 → 25.438 | 16.119 → 14.022 | 10.844 → 9.714 |
| 1000 | swap | 1.141 → 1.283 | 0.573 → 0.618 | 0.574 → 0.638 |
| 1000 | update | 1.804 → 1.670 | 1.287 → 1.221 | 0.485 → 0.495 |

| Rows | Process CPU, s | Peak footprint, MB |
| ---: | ---: | ---: |
| 100 | 0.354 → 0.334 | 26.494 → 26.551 |
| 1000 | 1.063 → 0.983 | 103.671 → 103.974 |

At 1,000 rows the combined build spent less time on six of seven edits. Swap rose by 0.142 ms.
At 100 rows removal and append were nearly flat, swap and update rose, and clear, replace and
create fell. Treat this as a small desktop sample. The isolated paragraph trial saw a larger
peak memory difference than this combined run. Neither measures retained memory after clearing.
Append sync still accounts for 44.407 ms in the larger case.
