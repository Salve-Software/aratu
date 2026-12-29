# ADR-0110: Content That Scrolls Both Ways

**Status:** Accepted
**Date:** 2026-12-25
**Version:** 1.2

---

## Context

A scroll element went one way (ADR-0012). A table or a map, which is wider and taller than its
element, had to be a vertical one in a horizontal one. A finger moves only one of those at a time,
since each drag belongs to one element, and what it throws goes on along that axis alone. Each has
an indicator that moves with the content of the other, and its own clip.

`UIScrollView` goes both ways when its content is larger both ways. Android has no such view for
apps: they write one.

What goes one way is nearly all that scrolls, and must not pay for this.

## Decision

**`both_ways()` has a `scroll` or a `list` go the other way too.** Its first way is that of its
content, sideways if it is `horizontal`. `position` is its place along the first way, and
`position_across` along the other. They change together, so what reads both never sees one without
the other. It is the same element with another way to go: one pane, one clip and the same layers,
whose offset has two parts that change.

**All that moves a pane along an axis is in a `Way`**: how far it went and may go, its insets, its
speed, its elastic edges, its signal and its indicator. A pane has one, and what goes both ways has
the other in a box. The rules of a way are the same for both, so there is one piece of code.

**The content of a column is as wide as the widest of it wants to be**, and at least as the element.
The others stretch to it. That of a row is as tall as the tallest. The layout does it (ADR-0095).

**Each way has an indicator of its own**, or none: `scroll_indicator` is that of the first way, and
`scroll_indicator_across` that of the other. Where both can show, they leave the corner free.

**A finger moves both ways freely**, with no lock to one of them, as `UIScrollView` does unless it
is told to. **What it throws is one movement**: it begins if the whole speed is enough, keeps its
direction and ends in both ways at once. Android's curve gets its time from the whole speed. Each
way still ends at its own edge, and springs back there, while the other goes on. The way is told to
the scene for both (ADR-0036).

**Among nested elements the way that the finger goes most decides.** A map that is at its end lets
the page around it take a finger that goes down, however much it goes sideways too.

**The rows of a list are as wide as the widest that was in sight**, and what is side by side in a
horizontal one as tall as the tallest (version 1.2). A list knows only the rows near the window, so
its width grows as wider ones come, and nothing jumps. It is forgotten when the list gets another
width or has no rows left. An app that knows the width gives it to its rows.

**An assistive technology gets one scroll element inside of another**, one for each way. Both phones
have actions for those, and what turns a page for them does not know of this.

**`Node::scrolls` says which ways have somewhere to go now**, for a layer with gestures of its own
that has to know what a finger scrolled.

**What only makes sense along one way is of the first**: pulling to refresh, headers that stick,
lists that start at their end or at a row, `near_start` and `near_end`, the keyboard that goes with
the finger, and the sheets that share a drag.

## Alternatives Considered

- **Two ways in each pane**, without a box. It is 216 bytes more in each of them, where a pane has
  744, and each frame goes through both.
- **A lock to one way**, as `isDirectionalLockEnabled`. It is off by default in UIKit, and could be
  asked for later.
- **A finger that moves two nested elements.** It works for any two, but the throw, the edges and
  the indicators would have to agree between elements that do not know each other.
- **The width of a list as a number that the app gives.** Rows have a width already.
- **The width of the rows in sight only.** It would shrink as a wide row leaves, and move the
  content under a finger.

## Consequences

Instructions in a frame, on a MacBook M4 (macOS 26.6.2, `--release`, no window, the lower quarter of
150 to 600 frames, without what it takes to count them). The first two columns are of the same
screens, which go one way:

| | Before | Now |
| --- | ---: | ---: |
| 200 rows, thrown | 5,092 | 4,655 |
| 200 rows, under a finger | 8,437 | 8,021 |
| A list of 10,000 rows, thrown | 5,750 | 4,921 |
| A list of 10,000 rows, under a finger | 9,854 | 8,631 |
| A page of 60 shelves, thrown | 74,683 | 72,759 |

The first version cost 1 to 8% more there, for each frame looked at two ways in each element. Now
those at rest are left out at once, and telling the positions allocates nothing. To mount a screen
costs the same.

| | One way | Both |
| --- | ---: | ---: |
| A table of 1,600 boxes, thrown | 4,711 | 5,759 |
| A table of 1,600 boxes, under a finger | 8,070 | 8,945 |

- No element is laid out, placed or written again while a table scrolls. A test counts it.
- A row wider than all before it lays out the rows in sight once more.
- A list goes the ways it was described with first: `Node::describe` with another is refused, as for
  its direction.
- The random screens and stories of nodes scroll both ways too, and compare with the same mounted at
  once. They found two bugs that one way had as well: what is in a mask was told to have scrolled
  with the content, and a frame told before the layout did not count new insets.

## Prior Art

- [`UIScrollView`](https://developer.apple.com/documentation/uikit/uiscrollview): a view that goes
  both ways if its content is larger both ways.

## References

- [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md),
  [ADR-0036](adr-0036-coasting-told-ahead.md), [ADR-0088](adr-0088-elements-changed-by-hand.md),
  [ADR-0098](adr-0098-lists-from-left-to-right.md)
- `crates/aratu-ui/src/host/way.rs`, `crates/aratu-ui/src/host/measure.rs`,
  `crates/aratu-layout/src/tests/both_ways.rs`
