# Label storage through a long-to-short transition

Apple M4, macOS 26.6.2 (25G83), Rust 1.95.0, ship profile, 2026-12-20.
Baseline `9bf070c` keeps every label for reuse. The candidate releases a vacant label when
its string and glyph vector together exceed 4 KiB of capacity. Both builds reuse slot indices.

## Protocol

Run the following commands once per revision, setting `arm=before` for the baseline and
`arm=after` for the candidate. Cargo reports the path of the test executable.

```sh
mkdir -p bench/build bench/results
cargo test --profile ship -p aratu-ui --lib --no-run --message-format=json |
  python3 -c 'import json, shutil, sys
files = [m["executable"] for m in map(json.loads, sys.stdin) if m.get("executable")]
assert len(files) == 1
shutil.copy(files[0], sys.argv[1])' "bench/build/retention-$arm"
cargo build --profile ship -p rows
cp target/ship/rows "bench/build/rows-retention-$arm"
```

With the candidate built last, let the machine settle and run:

```sh
python3 bench/retention.py bench/build/retention-before bench/build/retention-after
python3 bench/rows.py --before bench/build/rows-retention-before --pairs 2
```

The first driver runs the UI host without a window. For each size, the same host mounts labels
of 512 ASCII characters, removes all keys, then mounts the same number of new keys with the text
`Hi`. The viewport is 432 × 900 at scale 2. Each string and each vector of glyph IDs and relative
rectangles contributes its allocated capacity in bytes. This excludes paragraph internals, scene
slots, the atlas, allocator overhead and the renderer. The external process peak includes both
sizes and the initial long labels. It cannot measure how much the allocator returned to the OS.

The second driver checks the [ordinary row workload](2026-12-20-macos-rows.md) with the layers
backend. Both drivers use `bench/run.py` and run two forward and two reverse passes. Each result
is a median of four runs. For ordinary edits each run first takes the median of five rounds.

## Long labels

[Capacity and timing records](../../bench/results/retention-20261220.jsonl). Each capacity was
identical across all four runs of its build. Times are in ms, before → after.

| Labels | Long, bytes | Vacant, bytes | Short, bytes | Clear | Remount |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 1,280,000 | 1,280,000 → 0 | 1,229,000 → 9,800 | 0.159 → 0.226 | 0.273 → 0.282 |
| 1,000 | 12,800,000 | 12,800,000 → 0 | 12,290,000 → 98,000 | 3.466 → 5.723 | 4.021 → 2.579 |

At 1,000 labels this releases 12,192,000 bytes of string and glyph capacity after remount.
Dropping the old paragraphs on removal moves some work into clear. Clear alone costs an extra
2.26 ms in this workload.

## Ordinary rows

[Row records](../../bench/results/rows-retention-20261220.jsonl). Work, update and sync are
separate medians in milliseconds. The CPU and footprint figures cover the whole process.

| Rows | Edit | Work before → after | Update before → after | Sync before → after |
| ---: | --- | ---: | ---: | ---: |
| 100 | remove | 0.711 → 0.737 | 0.147 → 0.131 | 0.567 → 0.486 |
| 100 | append | 8.918 → 11.243 | 4.004 → 4.045 | 7.484 → 7.082 |
| 100 | clear | 1.463 → 1.405 | 0.266 → 0.291 | 1.130 → 1.063 |
| 100 | replace | 7.677 → 7.324 | 4.353 → 3.770 | 3.067 → 3.218 |
| 100 | create | 5.794 → 5.793 | 2.522 → 2.688 | 1.900 → 2.087 |
| 100 | swap | 0.367 → 0.212 | 0.156 → 0.111 | 0.238 → 0.096 |
| 100 | update | 0.775 → 0.450 | 0.470 → 0.288 | 0.280 → 0.173 |
| 1000 | remove | 8.096 → 5.662 | 1.845 → 1.077 | 6.051 → 4.584 |
| 1000 | append | 69.689 → 67.860 | 22.925 → 24.710 | 43.028 → 43.128 |
| 1000 | clear | 5.862 → 5.772 | 1.191 → 1.227 | 4.598 → 4.601 |
| 1000 | replace | 30.104 → 32.369 | 16.008 → 16.387 | 12.640 → 12.899 |
| 1000 | create | 24.871 → 23.418 | 13.748 → 13.817 | 10.141 → 9.690 |
| 1000 | swap | 1.891 → 1.173 | 0.877 → 0.572 | 0.979 → 0.579 |
| 1000 | update | 1.750 → 1.850 | 1.290 → 1.321 | 0.496 → 0.506 |

| Rows | Process CPU, s | Peak footprint, MB |
| ---: | ---: | ---: |
| 100 | 0.336 → 0.322 | 26.527 → 26.903 |
| 1000 | 0.985 → 0.980 | 107.439 → 109.487 |
