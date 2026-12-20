# ADR-0020: Virtualizing rows of known heights

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.0

---

## Context

A fixed pitch gives the visible interval by division. A feed with headers or expanded items
has no single pitch. Mounting it in a scroll element would build every item before the first
frame. The application can often supply heights from its data.

## Decision

Keep direct arithmetic for `list`. Let `variable_list` accept a vector of finite positive
heights or a closure returning one. The vector length is the count. Store cumulative heights
in logical points as `f64`. Add the preceding gaps when reading an offset. Changing the gap
then needs no new prefix table.

Binary searches find the first row pitch ending after the top and the first origin at or
beyond the bottom. The existing overscan, index signals, clips and coordinate rebasing apply
to both representations. When a slot takes a different height, update its layout before the
next placement. A replacement with unchanged total height must still invalidate the row window.
Preserve the absolute scroll position, clamped to the new extent.

`section_list` flattens a fixed sequence of headers and items into one such list. It retains
the flat index of each header. A memo per mounted row maps its current index to a header or
an item within a section. The row callback reads that memo when rendering and handling input.
An empty section contributes its header. Headers scroll with the content.

## Alternatives Considered

- A linear scan on every scroll ties the cost of a jump to its distance.
- A prefix tree permits incremental height changes, but the current input supplies a whole
  vector on each update.
- Measuring unknown items on demand needs estimates and a policy for anchoring the viewport
  as measurements replace estimates. This remains open.

## Consequences

Height lookup and placement take constant time per mounted row. Finding the visible window
takes logarithmic time for indexed heights. Each indexed row costs eight bytes of prefix data.
Replacing the vector rebuilds that table and temporarily holds both input and output. Recycled
rows of different heights require layout. Fixed-height lists retain constant-size geometry.

## References

- ADR-0012, ADR-0019
- [Scrolling benchmark](../benchmarks/2026-12-20-indexed-rows.md)
- `crates/aratu-ui/src/heights.rs`, `crates/aratu-ui/src/sections.rs`
