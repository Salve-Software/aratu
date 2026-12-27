# ADR-0098: Lists from left to right

**Status:** Accepted
**Date:** 2026-12-25
**Version:** 1.0

---

## Context

Shelves of cards, days of a calendar, pictures under a post: lists that go across are in most apps,
and often inside of one that goes down. `horizontal_scroll` mounts all that is in it. The rows of a
list (ADR-0012) are placed, measured, animated and put in order down the screen, by code that took
the vertical axis for granted in thirteen files.

## Decision

**`horizontal()` lays a scroll element out from left to right.** It is of any element that scrolls:
`horizontal_scroll()` is `scroll().horizontal()`, and `list(…).horizontal()` is a list whose rows
are side by side. What the list says of heights is of widths then. Its rows are as tall as the list.

**Rows ask their pane for its axis.** There is one list, whose pane already knew which way it
scrolls. The offset of a row, its length, the room in sight, the padding before the first row and
after the last, the gap, the measured size, the held row (ADR-0097), and what springs and leaves are
read along that axis. Only `aratu-ui` changes: to the scene a row is a layer or a rectangle as any
other.

**A row that is measured is as wide as its content.** An absolute box with no width is at most as
wide as its parent in CSS, and the parent of a row is as wide as all the rows are thought to be.
`Style::max_content` lifts that, as the width `max-content` of CSS does. It is kept with the lengths
that few boxes have, so a box takes 56 bytes as before.

**What goes only down says so.** Sticky headers and rows that are dragged into another order panic
in a horizontal list as it is mounted, and so does a list that is described again (ADR-0088) with
another axis.

## Alternatives Considered

- **A second list**, written for the other axis. Two copies of the code where most errors of lists
  were found, among them what was fixed by ADR-0064 and ADR-0082.
- **A list turned by 90 degrees, with each row turned back.** Shadows, native views, the wheel, the
  scroll indicator and assistive technologies would all have to know.
- **A length `max-content` for any box.** More than rows need, and each place where a width is
  solved would have to know it.
- **A width that is given again to each row** once its content is known. A row would be laid out
  twice, and one whose content grows would not grow.

## Consequences

A list that goes down costs what it did. In the measure of ADR-0097 a frame takes 417 µs of
processor time where it took 425 (347 to 462, and 389 to 456). With no window it takes 21.3 thousand
instructions of 20.7, as rows ask for their axis, in as many cycles.

A test (`crates/aratu-ui/src/tests/horizontal_list/turned.rs`) does the same at random to a list
that goes down and to one that goes across: fingers, wheels, positions, anchors, rows that come,
leave and turn around, with springs, pages, pulls and padding. What is seen in one is what is seen
in the other with x and y exchanged, in each of 60,000 stories, also half way through an animation.
The random screens (`crates/aratu-ui/src/tests/random.rs`) have a horizontal list too.

There is no direction from right to left yet, as in the rest of the layout.

## Prior Art

- [`max-content`](https://drafts.csswg.org/css-sizing-3/#max-content) in CSS.

## References

- [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md),
  [ADR-0022](adr-0022-measured-list-heights.md),
  [ADR-0097](adr-0097-lists-held-at-one-of-their-rows.md)
- `crates/aratu-ui/src/host/rows.rs`, `crates/aratu-ui/src/tests/horizontal_list.rs`,
  `crates/aratu-layout/tests/max_content.rs`
