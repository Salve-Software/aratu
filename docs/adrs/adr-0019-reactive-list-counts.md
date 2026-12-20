# ADR-0019: Reactive counts for virtualized lists

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.0

---

## Context

A fixed-height list used its count once when building the spacer. Rebuilding the list after
a data change lost its mounted rows and scroll position. A count can also change in the
same batch as a scroll request.

## Decision

Accept a fixed `usize` or a closure returning one through the same `IntoProp` mechanism as
other properties. Update the existing spacer, counting gaps only between rows. Clamp a
requested position against the extent after layout, then publish the resulting position.

Each mounted row owns a reactive scope. On shrink, detach rows beyond the new count, relink
the remaining siblings and dispose the removed scopes outside the host borrow. Scrolling
still recycles rows by writing their index signals. A count change that leaves the mounted
window intact keeps those rows and their subscriptions.

A long-lived owner can outlive thousands of child scopes. Before its ID vector grows, discard
IDs whose generation is no longer live. If the vector is still more than half full, reserve
room for another batch. This keeps repeated disposals from triggering a scan per insertion.
The regression test creates and disposes 1,024 children with one permanent sibling. The old
owner retained 1,025 IDs. The test now bounds the list at eight and checks that disposing the
owner cannot free a newly allocated, unrelated node in a recycled slot.

## Alternatives Considered

- Rebuilding all rows on every count change also discards unaffected row state.
- Keeping out-of-range rows hidden leaves their effects subscribed and their indices invalid.
- Removing every disposed child from the middle of its owner's vector makes disposal scan
  the sibling list.

## Consequences

A row scope costs one reactive node per mounted row. The owner occasionally scans its ID vector
when full and retains spare capacity. The count tracks indices, not stable keys. Use `each` for
identity across reordering. A row binding that also reads a shrinking collection can run before
the next layout retires its row. Use a checked lookup in that binding.

Tests cover growth from zero to 100,000 rows, shrinking after a two-million-point scroll,
gaps, cleanup, regrowth and both write orders for a batched count and position change.

## References

- ADR-0006, ADR-0012, ADR-0020
- `crates/aratu-ui/src/element.rs`, `crates/aratu-ui/src/host.rs`
- `crates/aratu-reactive/src/runtime.rs`
