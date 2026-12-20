# ADR-0017: Reusing paragraphs in vacant label slots

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.0

---

## Context

Removing a keyed child drains its glyphs and leaves a label slot on a free list. The next mount
replaced the whole label, dropping its text buffer and glyph vector. Repeated edits pay for that
allocation even when the new label fits in the existing storage.

## Decision

Reuse the paragraph and drained glyph vector when mounting into a free slot. Reset the metrics,
width, color and text before layout. Clear the placement state and bind the new layer. The
cosmic-text 0.19.0 buffer can reuse line storage while shaping new content.

On an M4 with macOS 26.6.2, ship builds, the update stage of appending 1,000 rows took 26.256 ms
before and 20.150 ms after. The median fell in all four adjacent process pairs. Whole append
work fell from 71.372 to 70.194 ms. See the [protocol and results](../benchmarks/2026-12-20-macos-row-text.md).

## Alternatives Considered

- Rebuilding the paragraph keeps initialization in one place but discards the existing capacity.
- A shared cache of shaped strings needs eviction and keys covering font and layout state.
  It would miss the unique IDs and labels in this workload.

## Consequences

Old allocations may outlive their content. At 1,000 rows median process CPU fell from 1.009 to
0.976 s while peak footprint rose from 103.769 to 108.119 MB. The process meter cannot attribute
that entire increase to a particular allocation. A long label followed by short ones can retain
excess capacity. ADR-0018 limits what vacant slots keep.

Tests compare a reset paragraph with a fresh one after a size and width change, check an empty
replacement, and exercise a reactive label mounted over a wrapped one.

## References

- ADR-0007, ADR-0013, ADR-0015, ADR-0018
- `crates/aratu-text/src/lib.rs`, `crates/aratu-ui/src/host.rs`
