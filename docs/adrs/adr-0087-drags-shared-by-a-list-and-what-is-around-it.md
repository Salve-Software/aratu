# ADR-0087: Drags Shared by a List and What is Around It

**Status:** Accepted
**Date:** 2026-12-24
**Version:** 1.0

---

## Context

A sheet over a map rests at half of the window with a list inside. A finger that drags the list up
raises the sheet, and once the sheet is whole the list scrolls, in the same drag. On the way down
the list goes back to its start, and then the sheet comes down.

A drag had one owner in Aratu. The element that could follow its first ten points had it until the
finger went (ADR-0032). With a list inside of an element that pans, either the list scrolled at half
of the window, or nothing in it did.

## Decision

**The list owns the drag, and what is around it takes parts of it.** An element with
`on_inner_drag(handler)` is told three things of each vertical scroll element inside, and returns
how much it takes:

- `Before(by)`, how far the content is to go, before it does;
- `Left(by)`, the part for which the content has no way left;
- `Released(speed)`, when the finger goes. A speed that is taken throws no list.

Where several elements are around a list, the outermost is asked first before it scrolls, and the
innermost first for what is left. The elastic effect and a pull to refresh get what nobody took.
`contain_drags` keeps the elements outside of it from being asked.

**A list at its end owns the drag too,** when something around it takes parts. The finger may turn
back, and then the list scrolls in the same drag.

**A sheet rests at stops.** `sheet(…).stops([0.45, 1.0])` gives it heights, as parts of the window.
Between them it is laid out at the height that shows, so that a list inside scrolls as far as it
should and what is under it stays in sight. Under the lowest stop it slides out as it did before,
which the compositor plays. It goes to the stop nearest to where the finger would be 0.2 seconds
later, or closes if that is nearer to the edge of the window. `at_stop(signal)` tells the stop to
the app and takes one from it, and `edge_to_edge()` leaves the edges to a list.

## Alternatives Considered

- **A pan that goes before what is inside.** The sheet would own the drag until it is whole, and the
  list would wait for the next one.
- **A drag that changes its owner.** Each new owner has to start where the last one stopped, with
  its own idea of what a point of the finger is, and back again when the finger turns.
- **A range of a signal in front of the scroll,** declared instead of worked out by a closure. A
  fling could go through it with no frame of the app (ADR-0036). It fits a header that collapses,
  which can follow `position` already, and not a sheet, which rests at stops and closes.
- **The sheet at its full height, moved down.** No layout while it is dragged. A list inside would
  end below the edge of the window, and so would a button under it.

## Consequences

The content of a sheet with stops is laid out in each frame between two of them. In
`examples/components`, a list of rows with two lines, that is what a list that grows costs: a row
now and then.

A fling is for the list alone. One that comes to the start of the list does not go on to the sheet.

Only a finger is shared. A wheel scrolls the list at any stop.

Drags of a scroll element that goes from side to side are told to nobody.

## Prior Art

- [`NestedScrollConnection`](https://developer.android.com/reference/kotlin/androidx/compose/ui/input/nestedscroll/NestedScrollConnection)
  in Compose: what is around a list is asked before it scrolls, after it did, and before it is
  thrown.

## References

- [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md),
  [ADR-0032](adr-0032-screens-stacked-by-one-position.md),
  [ADR-0070](adr-0070-components-in-a-crate-over-the-elements.md)
- `crates/aratu-ui/src/host/gestures/inner_drags.rs`, `crates/aratu-components/src/sheet/rise.rs`
