# ADR-0010: Placing Only What Layout Changed

**Status:** Accepted, except for where lengths are rounded: ADR-0080
**Date:** 2026-12-20, amended 2026-12-26
**Version:** 1.4

---

## Context

**Current Situation:**
`aratu-ui` uses taffy for flexbox. taffy already redoes only the dirty nodes and their ancestors;
the problem was in what ran after it.

ADR-0054 replaced taffy; what `place` skips, and why, is still this.

**Problem:**
After every layout, two passes walked the whole tree:

- taffy's rounding (`round_layout`), which goes down through every node on each `compute_layout`
- `aratu-ui`'s `place`, which read the layout of each node and wrote the rectangle into the scene

In `tiles` (`docs/benchmarks/2026-12-19-macos-tiles.md`), changing the counter's text cost in
proportion to the number of tiles, which had nothing to do with the change.

**Requirements:**

- Changing a node visits that node, its ancestors and what actually moved
- Edges on the physical pixel, with no gap between neighbors
- No dependency on an internal detail of taffy

---

## Decision

- **The nodes are kept in pre-order**, and each one stores where its subtree ends (`subtree_ends`).
  Skipping a subtree is skipping a contiguous range of the columns.
- **Whatever changes the layout marks the path up to the root** (`touched`). It is the same path
  that taffy dirties.
- **`place` skips a node's subtree** when the four conditions hold: the node is not marked, its box
  did not change, the parent did not change size and the scale is the same. The condition on the
  parent exists because percentage dimensions depend on its size.
- **An element that is painted elsewhere from where it is begins the walk itself** (`in_place`,
  version 1.3). One that first moves or fades gets a pane of its own (ADR-0088), and all that is in
  it is written again, but nothing around it has another place. From the root, the walk looks at
  each child of what it goes through. Of 1,000 rows of 7 elements, one that first fades takes 2.2 µs
  where it took 11.3 (MacBook M4, `--release`, medians of 300), and no row more is visited when
  there are more of them.
- **The layout tells of a box in which things moved while it stayed as it was** (version 1.4). Half
  of a height is something only once that height is given, and a padding of 5% follows the width
  around: neither changes the box. The layout marks each box that it laid out again inside though
  nothing in it had changed, `Tree::compute` says whether there is any, and only then `place` asks
  for the marks. Until then such a box had on the screen what it had before, until something else in
  it changed.
- **taffy's rounding is turned off** (`disable_rounding`). `place` rounds the edges of the
  accumulated box, only for the nodes it visits, to the physical pixel (`snap`): half a point is one
  pixel on a 2x screen.

Measured in `tiles` (MacBook M4, `--release`, main-thread work per frame, p50):

| Tiles | before   | after    |
| ----- | -------: | -------: |
| 180   | 373 µs   | 315 µs   |
| 1,800 | 1,801 µs | 1,508 µs |

The rest of the cost with 1,800 tiles came from the signals, fixed separately (ADR-0006,
version 1.1).

Locked in by `a_text_change_revisits_only_the_path_down_to_its_label` (504 nodes mounted, 3 visited
on a text change) and `edges_land_on_device_pixels`.

---

## Alternatives Considered

- **Comparing the layout of all the nodes and writing only the different ones.** The scene already
  ignores an equal rectangle; the cost was the visit, not the write.
- **Asking taffy which nodes got a new layout.** Version 0.17 does not expose that.
- **Keeping taffy's rounding and skipping only in `place`.** One whole pass per layout was left
  over, and the rounding was to the point, not to the pixel.

---

## Consequences

**Positive:**

- The cost of repositioning follows what moved
- Crisp edges on 2x and 3x screens for fractional dimensions in points

**Negative:**

- **The skip rule depends on what the layout uses.** It holds for flexbox with dimensions in points
  and percentages of the parent. A new property whose result depends on something else (the window
  size, for example) has to mark the affected nodes, or they are left with the old box and no error
  at all. In `aratu-layout` a random test walks each tree as `place` does, and finds what was left.
- **Moving a node still visits all of its descendants**, because their frames are places in the
  page. Nothing is written in the scene if the node has layers of its own (ADR-0080).
- **The position can now be half a point**, where before it was always whole. Whoever compares
  rectangles in a test has to account for the scale.

---

## Prior Art

- [Inside Flutter](https://docs.flutter.dev/resources/inside-flutter): a layout that goes no further
  down where a child is not dirty and gets the constraints that it had. Here, what comes after the
  layout stops in the same way.

---

## References

- `crates/aratu-ui/src/host.rs`
- `docs/benchmarks/2026-12-19-macos-tiles.md`
- ADR-0002, ADR-0006
