# Editing mounted rows on macOS

2026-12-20, Apple M4, macOS 26.6.2 (25G83), Rust 1.95.0, Swift 6.4. One Mac, no phone data.

```sh
cargo build --profile ship -p rows
mkdir -p bench/build bench/results
swiftc -O -D LAYERS -o bench/build/appkit-row-layers bench/macos/appkit-rows/main.swift
swiftc -O -o bench/build/appkit-rows bench/macos/appkit-rows/main.swift
python3 bench/rows.py > bench/results/rows-20261220.jsonl
```

Let the machine settle after building. Keep the display awake and the windows unobstructed.
The runner uses the external meter in `bench/run.py` in forward and reverse order at each size.
Aratu uses the layers backend. Swift uses either two text layers per layer or two text fields
per view. Each arm mounts all rows in a 432 × 900 point viewport with 28 point rows, a 60 point
number column and 14 point text.

After twelve ticks, create N rows, suffix every tenth label, swap the second and penultimate
rows, remove the middle row, append N, replace all 2N − 1 with N fresh rows, then clear. Leave
twelve ticks between edits. Each process runs five rounds with new IDs throughout.

Aratu times the app callback through present, excluding drawable acquisition. Swift times the
mutation through the run loop observer before waiting, which can include other main thread work.
Neither measures when pixels reach the display. Compare edits within each arm. Process CPU and
peak footprint use the same external meter across arms and include startup and teardown.

## Results

Each cell gives the forward and reverse runs in that order. Edit times are medians in ms,
CPU is seconds per process and peak footprint is in decimal MB.

| Rows | Arm | Create | Update | Swap | Remove | Append | Replace | Clear | CPU | Peak |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | aratu | 4.09 / 4.65 | 0.88 / 0.48 | 0.35 / 0.32 | 0.94 / 0.64 | 8.98 / 11.02 | 4.95 / 5.57 | 0.86 / 2.35 | 0.31 / 0.31 | 25.99 / 25.69 |
| 100 | layers | 7.98 / 9.34 | 0.73 / 0.62 | 0.07 / 0.08 | 0.72 / 0.49 | 5.78 / 13.19 | 6.79 / 17.30 | 1.19 / 2.26 | 0.26 / 0.36 | 33.78 / 33.39 |
| 100 | views | 25.66 / 24.74 | 1.25 / 1.24 | 1.29 / 1.44 | 3.59 / 5.53 | 31.94 / 35.56 | 37.09 / 47.77 | 9.42 / 9.84 | 0.72 / 0.77 | 32.03 / 32.36 |
| 1000 | aratu | 27.74 / 27.31 | 1.69 / 1.79 | 0.62 / 0.62 | 4.55 / 7.97 | 68.42 / 56.40 | 40.08 / 37.48 | 9.27 / 10.18 | 1.10 / 1.05 | 102.19 / 106.28 |
| 1000 | layers | 44.19 / 44.50 | 2.87 / 2.69 | 0.12 / 0.13 | 1.20 / 0.80 | 55.75 / 60.39 | 70.34 / 72.61 | 7.66 / 8.69 | 1.05 / 1.09 | 188.61 / 188.50 |
| 1000 | views | 233.55 / 215.05 | 4.49 / 4.43 | 2.24 / 2.17 | 18.90 / 16.70 | 270.81 / 273.73 | 558.65 / 588.72 | 81.33 / 83.23 | 6.53 / 6.47 | 133.07 / 123.21 |

[Raw process records](../../bench/results/rows-20261220.jsonl) · [ADR-0015](../adrs/adr-0015-measuring-mounted-row-edits.md)

At 1,000 rows, process CPU overlaps for Aratu and native layers. Aratu has the lowest peak
footprint in both orders. The internal results point in different directions. Aratu reports
less time for creation, update and replacement than native layers, and more for swap, removal
and clear. Append changes order between runs. Break down removal before choosing an optimization.
