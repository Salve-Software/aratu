# ADR-0097: Lists held at one of their rows

**Status:** Accepted
**Date:** 2026-12-25
**Version:** 1.0

---

## Context

A conversation opened from a search shows the message that was found, a calendar opens at today, and
a feed goes back to the post that was open. The row is in the middle of a list whose heights are not
known: they are measured as rows are mounted (ADR-0022), so where the row is changes while the list
comes to it, and again when an image above it arrives.

An app can compute an offset and write `position`. It does not know the heights either, so it writes
again once they are measured, a frame late: the list is seen going to another place first.

## Decision

**`anchored(Anchor { row, at })` names the row, and not an offset.** `at` is where in the view it
is: at the start for 0, in the middle for 0.5, at the end for 1. The room that padding and
`content_insets` take is not counted. It comes from a signal as other properties do, and another
anchor takes the list to it at once.

**The offset follows from the heights, in the frame that measures them.** Each time that a list is
placed, its offset is the one that puts the row there, between the start and the end of the content.
`position` tells where that is, and nobody writes it. A list opens at its row in its first frame.

**It is held until the content is scrolled.** Rows that are measured, that come before it or leave,
and a view that changes size do not move it. As in ADR-0082, scrolling is noticed and not told: an
offset other than the one the anchor gave was scrolled, by a finger, a wheel or the app. A finger
that pulls content that is at its start lets go of the row too.

**A row is that of its item.** In a list with keys (ADR-0064) the anchor goes where its item goes,
and is let go when the item leaves. The app may say the row of an item as a function of its items:
the same item at another index is not another anchor, so it does not take the user back to it. In a
list without keys an anchor is of an index.

**An anchor waits for its row** in a list that does not have it yet, as one that is still loading.

While a list is held `stick_to_end` (ADR-0082) waits, and goes on from wherever the row is let go.

## Alternatives Considered

- **A `scroll_to(row)` that the app calls**, as in RecyclerView and FlatList. It is of one moment:
  the app calls it again as heights are measured, and has to know when the user has taken over.
- **An effect that writes `position` when a height changes.** The frame that measures would show the
  old offset with the new heights, which is the jump that this is for.
- **Only the row at which a list opens**, as `initialFirstVisibleItemIndex` in Compose. Rows that
  load above it later would push it away, and a list that is there already could not be taken to a
  row.
- **Every list held at the item in the middle of what is seen.** ADR-0022 and ADR-0064 keep the row
  at the top in place, for lists of which the app says nothing.

## Consequences

A list with no anchor costs what it did. On a MacBook with an M4 (macOS 26.6.2, `ship`), the example
`list` with `--count 1000 --measure --variation 20 --speed 64 --auto` takes 425 µs of processor time
a frame before and 421 after, medians of 9 interleaved runs of 600 frames on 2026-12-25 (389 to 456,
and 383 to 455). With no window, a frame that scrolls goes from 20.7 to 20.8 thousand instructions.

A list of 1,000 rows that opens at the one in its middle builds fewer than 16 of them.

The random screens (`crates/aratu-ui/src/tests/random.rs`) have a list whose anchor changes: 2,000
of them, with 30 changes each, look at rest as one mounted anew with the same anchor. Another test
compares 4,000 stories of lists that are measured with new lists held at the same row.

An item that comes back after it was let go is not held again until the app names another one, or
none, in between.

## Prior Art

- [`scrollPosition(id:anchor:)`](<https://developer.apple.com/documentation/swiftui/view/scrollposition(id:anchor:)>)
  in SwiftUI: a scroll view tied to the name of what it shows, and to a place in the view.

## References

- [ADR-0022](adr-0022-measured-list-heights.md), [ADR-0064](adr-0064-rows-told-apart-by-keys.md),
  [ADR-0082](adr-0082-lists-that-start-at-their-end.md)
- `crates/aratu-ui/src/host/row_anchor.rs`, `crates/aratu-ui/src/tests/row_anchor.rs`
