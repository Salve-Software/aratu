# Scrolling with supplied row heights

Apple M4, macOS 26.6.2, Rust 1.95.0, 2026-12-20, ship profile, adaptive backend.
Build `0ec1e6d` and save its list binary as `bench/build/list-uniform`. Build `915ae06`
from the same workspace configuration. Keep the display awake, let the machine settle and run:

```sh
cargo build --profile ship -p list
for n in 10000 100000; do
  python3 bench/ab.py --frames 600 --reps 2 \
    "before=bench/build/list-uniform --auto --json --count $n" \
    "fixed=target/ship/list --auto --json --count $n" \
    "indexed=target/ship/list --auto --json --count $n --variation 0" \
    "mixed=target/ship/list --auto --json --count $n --variation 32"
done
```

Before and fixed both use direct arithmetic. Indexed supplies the same 64-point height for
every row. Mixed alternates 64 and 96 points. All use an eight-point gap and scroll twelve
points per frame. Mixed changes the number of rows visible and how often rows are recycled.
It exercises resizing and cannot isolate the cost of a lookup. The external meter subtracts
a two-frame run from a 602-frame run for process CPU per frame. Two passes in opposite orders
give a range, with little evidence about small differences.

| Rows | Layout | CPU/frame, µs | Main work p99, µs | Peak, MB |
| ---: | --- | ---: | ---: | ---: |
| 10,000 | Before | 336 | 668 | 19 |
| 10,000 | Fixed | 281 | 561 | 19 |
| 10,000 | Indexed | 313 | 728 | 19 |
| 10,000 | Mixed | 312 | 606 | 19 |
| 100,000 | Before | 315 | 669 | 19 |
| 100,000 | Fixed | 309 | 705 | 19 |
| 100,000 | Indexed | 307 | 720 | 20 |
| 100,000 | Mixed | 291 | 601 | 20 |

At 100,000 rows fixed and indexed CPU ranges overlap. Indexed uses an additional 800,000 bytes
of prefix data and has a higher rounded process peak. At 10,000 rows indexed p99 lies above
the fixed range. The mixed arm draws fewer rows per viewport. These runs cover scrolling,
not repeated replacement of the height vector.

Full ranges for [10,000 rows](../../bench/results/variable-10000-20261220.md) and
[100,000 rows](../../bench/results/variable-100000-20261220.md).
