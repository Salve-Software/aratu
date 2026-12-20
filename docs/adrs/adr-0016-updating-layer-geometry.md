# ADR-0016: Updating layer geometry on mounted row edits

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.0

---

## Context

Removing the middle row moves every glyph below it. The scene already records new positions
without rewriting styles. The compositor backend still sent visibility, position and bounds
to every moved node. The upload stage includes this work even on a backend with no GPU buffer
writes.

## Decision

Use the rectangle already cached per slot to recognize a translation. Set only the position
when width and height are unchanged. Keep visibility and bounds updates on the resize path.
The clipper has separate visibility rules and keeps its existing path.

The [measurements](../benchmarks/2026-12-20-macos-row-sync.md) use the ship profile on an
Apple M4 with macOS 26.6.2. At 1,000 rows median removal sync fell from 6.679 to 6.164 ms.
At 100 rows it rose from 0.593 to 0.674 ms. Keep the change for the larger list and the
reduction from three property setters to one per translated node.

Hide an empty rectangle without resetting its position and bounds. On reuse, a positive size
always differs from the cached empty size, so the full placement path restores the geometry.
At 1,000 rows clear sync fell from 7.907 to 4.514 ms. At 100 it fell from 1.470 to 0.805 ms.

## Alternatives Considered

- Updating every property keeps one code path but repeats two setters on every translated glyph.
- Moving the whole layer also moves rows above the deletion. Giving every row a separate layer
  would change the scene structure and the cost of scrolling.

## Consequences

The backend must keep its cached rectangle consistent with the node when a slot is reused.
The shared pixel test moves a non-square glyph, removes it and reuses its slot at the origin.
The edit still scales with the number of moved glyphs. Total CPU at 1,000 rows was effectively
unchanged for translations. Hiding alone reduced median process CPU from 1.038 to 1.004 s
at 1,000 rows, but median append work rose from 68.486 to 73.052 ms. The hidden node retains
stale geometry until reuse. Do not infer a hidden slot's logical position from its CALayer.

## References

- ADR-0009, ADR-0015
- `crates/aratu-metal/src/layers.rs`, `crates/aratu-render/src/conformance.rs`
