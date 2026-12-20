# Text laid out from cached words

2026-12-20, Apple M4, macOS 26.6.2 (25G83), Rust 1.95.0, `ship` profile. One Mac, no phone data.

Compares `331dbb7` with `46a4870`, which adds three changes to `aratu-text`: FxHash for the glyph
raster cache, no second layout at a width the unwrapped lines fit in, and left-to-right text laid
out from a cache of shaped words ([ADR-0023](../adrs/adr-0023-text-from-cached-words.md)). Both
binaries carry the same measurement test, added to the first revision for this comparison.

```sh
cargo test --profile ship -p aratu-ui --no-run   # once per revision, copied to bench/build
python3 bench/text.py bench/build/aratu-ui-text-before bench/build/aratu-ui-text-after --pairs 3
```

Each process mounts a scroll element with an `each` of 1,000 rows, then 150 times creates 1,000
rows of 24 points with two 14-point labels and clears them, in a 432 × 900 viewport at scale 2.
The first label is the row's number. In `repeated` the second is `a row of the list` in every row;
in `unique` it is three words made unique by the number (`w7 q7 z7`), so no word is ever found in
the cache. The test reports the median round; the meter in `bench/run.py` reports peak footprint
of the whole process. No backend runs: this is the UI host and the text system alone.

## Results

Medians of six runs per build and case, three in each order.
[Raw records](../../bench/results/text-20261220.jsonl).

| Labels | Create and clear, ms | Peak footprint, MB |
| --- | ---: | ---: |
| repeated | 10.07 → 3.49 | 28.4 → 15.3 |
| unique | 11.00 → 6.54 | 32.9 → 16.4 |

Steps measured one at a time with `release` test binaries, six interleaved runs of 150 rounds:

| Change | Repeated, ms | Unique, ms |
| --- | ---: | ---: |
| FxHash for raster keys | 12.22 → 11.62 | — |
| Keep the unwrapped layout at fitting widths | 12.07 → 10.07 | — |
| cosmic-text's `shape-run-cache` (rejected) | 9.71 → 7.24 | 10.95 → 11.53 |
| Words from the cache of ADR-0023 | 9.96 → 3.93 | 10.88 → 7.31 |

`shape-run-cache` also raised the peak footprint from 28.5 to 43.2 MB with repeated labels and
from 32.8 to 86.4 MB with unique ones.

## Reading

Before these changes, a profile of the same loop spent 52% of its samples shaping text inside
cosmic-text, 16% laying lines out again from taffy's measure callback and 5% hashing raster keys
with SipHash. Taffy's own flexbox work was a small share. With unique words the new path still
shapes every word through cosmic-text's `ShapeWord`; the saving there comes from skipping the
buffer, the bidi analysis, the ellipsis shaped for every line and the layout structures. The
footprint falls because a paragraph keeps 16 bytes per glyph instead of a cosmic-text buffer.

A real screen sits between the two cases: interface strings and common words repeat, names and
numbers do not. This measures creation and clearing only, not drawing; the backends' share of a
row edit is in [the row benchmark](2026-12-20-macos-rows.md).
