# ADR-0022: Measure virtual rows and preserve the viewport anchor

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.0

---

## Context

A row with wrapping text or expandable content can only report its height after layout. A list
still needs an extent and a starting row before that layout runs. As estimates are replaced by
measurements, changes above the viewport can otherwise move the item the user is reading.

## Decision

`measured_list` accepts a fixed or reactive count and a finite estimate of at least one point.
Taffy lays out the recycled row at the spacer's width with its intrinsic or explicit point height.
A percentage height on the row root is treated as auto so its height cannot depend on the list's
estimated extent. Rows that lay out to less than one point reserve one point in the index.

Store height deltas from the estimate in a Fenwick tree indexed by logical row. Walking the tree
from its largest power of two finds the viewport bounds without issuing a separate prefix query
at each step. Mounted rows are measured after layout. Width changes discard old measurements
and remeasure the mounted rows. Shrinking the count discards measurements for removed indices.

Before applying a batch of measurements, capture the logical row at the top of the viewport and
the distance from its origin, including any gap after the row. Keep that row at the same viewport
position after updating the index, limited by the new row pitch and the list's scroll bounds. The signal
bound to `position` receives the corrected, clamped position.

## Alternatives Considered

- Premeasure the full list at its eventual width. This would build every item before the first
  frame and repeat the work on resize.
- Rebuild the cumulative height array used by `variable_list`. This would scan the list on a
  scroll frame that discovers even one different height.
- Preserve the absolute offset on measurement. An item on screen would move if estimates ahead
  of it changed. `variable_list` still preserves its absolute offset for application updates.

## Consequences

An estimate covers each unseen row. A change to a single measured height and a search for an
index each take logarithmic time. The first correction allocates eight bytes per row. Count
growth and a width change can initialize that storage again. Measuring can require an additional
layout pass to resize the spacer and can mount extra rows if the estimate is far from their
actual height. Measurements belong to indices for the lifetime of the list. A data reorder
can reuse old estimates for offscreen indices until those rows are visited again.

## References

- [ADR-0019](adr-0019-reactive-list-counts.md)
- [ADR-0020](adr-0020-indexed-row-heights.md)
