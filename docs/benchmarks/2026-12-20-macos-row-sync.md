# Synchronizing mounted rows with Core Animation

Apple M4, macOS 26.6.2 (25G83), Rust 1.95.0, 2026-12-20. Both binaries use the ship profile
and the layers backend. Keep the display awake, let builds settle and run each pair in both
orders. The driver uses the process meter from `bench/run.py`.

```sh
cargo build --profile ship -p rows
mkdir -p bench/build bench/results
cp target/ship/rows bench/build/rows-before
# Apply the change under test.
cargo build --profile ship -p rows
python3 bench/rows.py --before bench/build/rows-before --pairs 2
```

The [mounted row protocol](2026-12-20-macos-rows.md) defines the edits. Each cell shows the
median of four process medians per build, five rounds per process. Times are milliseconds.
Update covers application and UI work. Sync is the shell's upload stage, including changes to
the layer tree. Work also includes encode and present. Independently computed medians need
not sum to the median of the total. CPU and footprint cover the entire process.

## Moving nodes without resetting their bounds

Baseline `4108590`. The candidate skips the visibility and bounds setters when only position
changes. [Raw measurements](../../bench/results/rows-position-20261220.jsonl).

| Rows | Edit | Work before → after | Update before → after | Sync before → after |
| ---: | --- | ---: | ---: | ---: |
| 100 | remove | 0.735 → 0.834 | 0.204 → 0.165 | 0.593 → 0.674 |
| 100 | append | 14.786 → 10.741 | 3.856 → 3.906 | 10.070 → 8.765 |
| 100 | clear | 1.870 → 2.260 | 0.252 → 0.307 | 1.605 → 1.982 |
| 100 | replace | 7.438 → 6.624 | 4.423 → 3.746 | 3.290 → 3.445 |
| 100 | create | 7.314 → 7.034 | 3.311 → 2.899 | 2.544 → 2.435 |
| 100 | swap | 0.266 → 0.349 | 0.123 → 0.132 | 0.139 → 0.213 |
| 100 | update | 0.631 → 0.625 | 0.373 → 0.381 | 0.231 → 0.246 |
| 1000 | remove | 8.448 → 7.831 | 1.834 → 1.475 | 6.679 → 6.164 |
| 1000 | append | 70.823 → 69.373 | 23.345 → 23.533 | 43.192 → 43.028 |
| 1000 | clear | 9.021 → 9.140 | 1.196 → 1.251 | 7.801 → 7.830 |
| 1000 | replace | 37.087 → 36.153 | 18.512 → 17.728 | 16.008 → 16.723 |
| 1000 | create | 27.623 → 28.242 | 15.720 → 15.966 | 11.397 → 11.280 |
| 1000 | swap | 1.828 → 1.055 | 0.865 → 0.559 | 0.947 → 0.496 |
| 1000 | update | 1.832 → 1.760 | 1.344 → 1.265 | 0.501 → 0.476 |

| Rows | Process CPU, s | Peak footprint, MB |
| ---: | ---: | ---: |
| 100 | 0.360 → 0.344 | 26.346 → 25.666 |
| 1000 | 1.044 → 1.045 | 106.726 → 107.931 |

The candidate is `94c615f`. Removal sync at 1,000 rows fell in three of four adjacent pairs.
At 100 rows the median rose. The two 1,000-row process CPU medians differ by 1 ms over five
rounds. Append still spends about 43 ms in sync. The measurements support a narrower change to
the movement path and give little evidence of a change in total CPU.

## Hiding empty slots without resetting geometry

Baseline `94c615f`. When either dimension is nonpositive the candidate only hides the node.
[Raw measurements](../../bench/results/rows-hide-20261220.jsonl).

| Rows | Edit | Work before → after | Update before → after | Sync before → after |
| ---: | --- | ---: | ---: | ---: |
| 100 | remove | 0.879 → 0.691 | 0.184 → 0.154 | 0.681 → 0.508 |
| 100 | append | 8.261 → 12.551 | 4.137 → 3.815 | 5.874 → 8.943 |
| 100 | clear | 1.817 → 1.028 | 0.288 → 0.223 | 1.470 → 0.805 |
| 100 | replace | 7.224 → 7.434 | 3.442 → 3.900 | 3.331 → 2.546 |
| 100 | create | 6.698 → 6.796 | 3.072 → 3.557 | 2.398 → 1.943 |
| 100 | swap | 0.268 → 0.364 | 0.116 → 0.147 | 0.152 → 0.210 |
| 100 | update | 0.625 → 0.681 | 0.407 → 0.429 | 0.219 → 0.252 |
| 1000 | remove | 7.050 → 6.966 | 1.247 → 1.281 | 5.615 → 5.685 |
| 1000 | append | 68.486 → 73.052 | 25.892 → 27.109 | 42.749 → 43.314 |
| 1000 | clear | 9.123 → 5.864 | 1.190 → 1.222 | 7.907 → 4.514 |
| 1000 | replace | 35.857 → 32.799 | 17.058 → 17.748 | 15.975 → 11.867 |
| 1000 | create | 29.274 → 26.764 | 16.376 → 16.219 | 12.153 → 10.046 |
| 1000 | swap | 0.640 → 1.500 | 0.376 → 0.741 | 0.297 → 0.759 |
| 1000 | update | 1.727 → 1.722 | 1.247 → 1.294 | 0.476 → 0.445 |

| Rows | Process CPU, s | Peak footprint, MB |
| ---: | ---: | ---: |
| 100 | 0.351 → 0.347 | 26.453 → 26.559 |
| 1000 | 1.038 → 1.004 | 106.268 → 104.629 |

The candidate is `41b3430`. Clear sync fell at both sizes. At 1,000 rows the median fell from
7.907 to 4.514 ms, and replace sync fell from 15.975 to 11.867 ms. Append work rose at both
sizes and swap varied widely. The benchmark provides no evidence of a faster append. This
change targets hiding, with a full geometry update the next time the slot becomes visible.
