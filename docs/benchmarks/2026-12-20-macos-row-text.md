# Reusing paragraphs when keyed children leave

Apple M4, macOS 26.6.2 (25G83), Rust 1.95.0, cosmic-text 0.19.0, 2026-12-20.
Baseline `9051064` and the candidate both use the ship profile and the layers backend.
The candidate resets the paragraph and retains the emptied glyph vector in each recycled
label slot. All new keys still get new text. No shaped run is shared between labels.

```sh
cargo build --profile ship -p rows
mkdir -p bench/build bench/results
cp target/ship/rows bench/build/rows-hide
# Apply the label reuse change.
cargo build --profile ship -p rows
python3 bench/rows.py --before bench/build/rows-hide --pairs 2
```

Follow the [row protocol](2026-12-20-macos-rows.md). The external meter is `bench/run.py`.
Each number is the median of four process medians, five rounds per process, with two forward
and two reverse passes per size. Work, update and sync are in ms and aggregated independently.
The change targets update. Sync includes Core Animation. Process totals include startup and
teardown. [Raw records](../../bench/results/rows-reuse-20261220.jsonl).

| Rows | Edit | Work before → after | Update before → after | Sync before → after |
| ---: | --- | ---: | ---: | ---: |
| 100 | remove | 0.742 → 0.436 | 0.167 → 0.121 | 0.603 → 0.315 |
| 100 | append | 10.480 → 6.955 | 3.630 → 1.643 | 7.329 → 4.804 |
| 100 | clear | 0.684 → 1.168 | 0.168 → 0.236 | 0.517 → 0.956 |
| 100 | replace | 5.387 → 4.789 | 3.051 → 1.828 | 2.348 → 2.558 |
| 100 | create | 4.838 → 5.219 | 1.901 → 1.711 | 1.102 → 1.650 |
| 100 | swap | 0.372 → 0.218 | 0.149 → 0.093 | 0.223 → 0.126 |
| 100 | update | 0.454 → 0.575 | 0.271 → 0.340 | 0.183 → 0.248 |
| 1000 | remove | 6.832 → 6.712 | 1.366 → 1.233 | 5.465 → 5.434 |
| 1000 | append | 71.372 → 70.194 | 26.256 → 20.150 | 43.228 → 44.228 |
| 1000 | clear | 5.364 → 5.612 | 1.177 → 1.213 | 4.225 → 4.273 |
| 1000 | replace | 33.833 → 31.633 | 17.731 → 16.744 | 12.989 → 13.837 |
| 1000 | create | 26.204 → 23.851 | 15.508 → 13.790 | 9.706 → 9.084 |
| 1000 | swap | 1.031 → 0.538 | 0.465 → 0.273 | 0.540 → 0.272 |
| 1000 | update | 1.945 → 1.737 | 1.424 → 1.284 | 0.515 → 0.472 |

| Rows | Process CPU, s | Peak footprint, MB |
| ---: | ---: | ---: |
| 100 | 0.333 → 0.282 | 26.543 → 26.404 |
| 1000 | 1.009 → 0.976 | 103.769 → 108.119 |

At 1,000 rows, the update stage of append fell in all four adjacent pairs. Its median fell
from 26.256 to 20.150 ms. Whole append work changed less, from 71.372 to 70.194 ms, with
44.228 ms spent in sync in the candidate. Process CPU fell by 0.033 s over five rounds and
median peak footprint rose by 4.350 MB. At 100 rows, append update also fell, but whole
create and clear work rose. These results concern repeated mounts with available slots.
They do not measure an improvement to the first mount.
