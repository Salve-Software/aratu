# ADR-0082: Lists that start at their end

**Status:** Accepted
**Date:** 2026-12-24
**Version:** 1.1

---

## Context

A conversation opens at its last message. New ones come at the bottom and push the others up, older
ones are loaded above the first, and the keyboard takes half of the view from below. A list that
counts its offset from the top does the opposite of what is wanted in each case: it opens at the
oldest message, stands still while new ones come under it, and lets the keyboard cover the last
ones.

Nearly every framework has an answer: `reverseLayout` in Compose, `reverse` in Flutter, `inverted`
in React Native, `defaultScrollAnchor(.bottom)` in SwiftUI. UIKit has none, and apps flip a table
over and each of its cells back.

## Decision

**`stick_to_end()` moves the offset, and nothing else.** Rows keep their order, their index and
their place from the top. What changes is what the offset does when something around it does:

- It starts at the end, unless the app gave a position other than 0. While it is at the end it stays
  there, whatever comes, leaves or is measured.
- Scrolled away, it does not move as rows come at the end, so that what is read stays.
- When the view changes height, what is at its bottom stays at its bottom, wherever the list is. The
  padding at the end counts as out of the view, so a bar or a keyboard may cover the list or push
  it.
- When rows with keys (ADR-0064) come, leave or grow, the row at the bottom of the view is the one
  that stays, and not the one at the top. At the very top that is what lets older rows be put in.
- While a finger drags it only the finger moves it. A keyboard that goes down under the finger
  (ADR-0044) gives the view back what the finger already moved.

**Scrolling away is noticed, not told.** The pane keeps the offset, the extent and the room it had
when it was last placed. An offset that is another one by the next time was scrolled, by whatever
did it, and is or is not at the end that there was. The two that change it for the content,
measuring and keys, say so.

**A few rows are at the bottom**, by their offset and not by their layout, since version 1.1. The end of what
scrolls is where the last row is over what covers the bottom, also if that is before the start. So the
offset of a few rows is under zero: -180 for 120 points of rows in a view of 300. With `content_insets`,
the list goes from where the first row is under the header to its end, and nowhere if all of them fit in
between. It is one sum for few rows and for many, and nothing is looked for in the layout.

The rows go up as others come although nobody scrolls, so what springs and what leaves are measured on
the screen, and not in the list.

**A position past the end is the end**, as `position.set(f64::INFINITY)`, for the message that was
just sent.

## Alternatives Considered

- **An inverted axis**, as Compose and Flutter have it: offset 0 is the end. New rows would need no
  care, but every reader of an offset would have to know the way: the culling of ADR-0040, tracks,
  sticky headers, assistive technologies, the app's own `position`. And row 0 would be the last.
- **`Justify::SafeEnd`**, the `safe flex-end` of CSS, as in version 1.0. The layout put a few rows at the
  bottom, and what scrolls began at the top of the view: with `content_insets` they could be scrolled
  behind the bar. To begin at the first row, the room above it has to be found in the layout again. The
  heights of measured rows do not add up to the last bit to what the layout made of them, so it was not
  found in 1,883 of 6,601 short lists on the pixels of seven kinds of phones.
- **Flipping the list and each row back**, by a scale of −1. The oldest trick, and it turns over
  shadows, native views, the wheel and the scroll indicator.
- **A `scroll_to_end` that the app calls** when a message comes. It is always a frame late for the
  keyboard, and each app writes again when not to call it.
- **Counting the offset from the end** inside of the pane alone. What is appended out of sight would
  then need the care that prepending needs now, and a list that is measured from the top would be
  measured from both.

## Consequences

In tests with no clock: lists of fixed, given and unknown heights, and a scroll element with
children, open with their last row at the last pixel. With an estimate of 20 or 200 points for rows
of 90 and of 24, a list of 5,000 builds fewer than 45 rows to get there. The random screens
(`crates/aratu-ui/src/tests/random.rs`) have such a list, in a view that changes height, with rows
that come, go, turn around and are cut short while others are on their way: 700 of them with 30
changes each look at rest as one mounted anew.

`animate_layout` springs every row in sight as one comes, each in a layer of its own.

A row that leaves used to go along with what was scrolled under it. It now stays where it was on the
screen, in every list.

Without keys a list cannot tell a row put in above from one put in below, and takes it for the
latter.

A signal says that the end is in sight, for a button that goes there (ADR-0083).

## Prior Art

- [`safe`](https://drafts.csswg.org/css-align-3/#overflow-values) in CSS: at the end if it fits, and
  from the start if it does not.
- [`inverted`](https://reactnative.dev/docs/flatlist#inverted) in React Native: a list turned over
  by a scale of −1. It is one of the alternatives above.

## References

- [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md),
  [ADR-0022](adr-0022-measured-list-heights.md),
  [ADR-0044](adr-0044-the-screen-and-the-keyboard-together.md),
  [ADR-0064](adr-0064-rows-told-apart-by-keys.md)
- `crates/aratu-ui/src/host/end_anchor.rs`, `crates/aratu-ui/src/host/keyed_rows.rs`,
  `crates/aratu-ui/src/tests/end.rs`, `examples/chat`
