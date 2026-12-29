# ADR-0022: Measure virtual rows and preserve the viewport anchor

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.1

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

Store height deltas from the estimate in a sparse binary tree of 64-row blocks. Allocate a
Fenwick block when a row in it first differs from the estimate. The tree expands to cover
corrections as they arrive. Both missing subtrees and the suffix beyond the tree use the
estimate. Branches store the sum of both children, so a viewport bound walks one path through
the branches and one Fenwick block, or searches the estimated suffix with a constant correction.
Mounted rows are measured after layout. Width changes release the tree and remeasure the mounted
rows. A count reduction drops out-of-range branches and trims the boundary block.

Before applying a batch of measurements, capture the logical row at the top of the viewport and
the distance from its origin, including any gap after the row. Keep that row at the same viewport
position after updating the index, limited by the new row pitch and the list's scroll bounds. The signal
bound to `position` receives the corrected, clamped position.

## Alternatives Considered

- Premeasure the full list at its eventual width. This would build every item before the first
  frame and repeat the work on resize.
- Rebuild the cumulative height array used by `variable_list`. This would scan the list on a
  scroll frame that discovers even one different height.
- Allocate a single dense Fenwick array, as in version 1.0. The first correction reserved
  eight bytes for every logical row. A paged array with a dense directory would still have
  storage proportional to the full count.
- Preserve the absolute offset on measurement. An item on screen would move if estimates ahead
  of it changed. `variable_list` still preserves its absolute offset for application updates.

## Consequences

An estimate covers each unseen row. A single measurement update and a search for an index
each take logarithmic time in the logical count. Each allocated block stores 512 bytes of
corrections. The tree adds an allocation per occupied branch, and a traversal that touches
every block retains the full correction data plus branch overhead. Clearing the measurements
visits the allocated tree. Measuring can require an extra layout pass to resize the spacer and
can mount extra rows if the estimate is far from their actual height. Measurements belong to
indices for the lifetime of the list. A data reorder can reuse old estimates for offscreen
indices until those rows are visited again.

## Prior Art

- P. M. Fenwick, [A new data structure for cumulative frequency
  tables](https://doi.org/10.1002/spe.4380240306), 1994: the trees inside of the blocks.
- [CSS Scroll Anchoring](https://drafts.csswg.org/css-scroll-anchoring-1/): what is read stays in
  its place while the content before it changes.

## References

- [ADR-0019](adr-0019-reactive-list-counts.md)
- [ADR-0020](adr-0020-indexed-row-heights.md)
- [Measured height index benchmark](../benchmarks/2026-12-20-sparse-measured-heights.md)
