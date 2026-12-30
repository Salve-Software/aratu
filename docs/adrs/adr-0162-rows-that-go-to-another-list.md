# ADR-0162: Rows That Go to Another List

**Status:** Accepted
**Date:** 2026-12-30
**Version:** 1.0

---

## Context

The rows of one list are put in order by hand (ADR-0086). A board has several lists, as those of what is to do, under
way and done, and a card goes from one to another. The same drag throws something away over a trash can, or puts it into
a list that is closed.

Between two lists all changes at once. The row that the finger holds is gone, and with it the element that the drag was
for. Another one with the same item is built by the other list, maybe later than in the same frame: a database tells one
list that it lost a row before it tells the next one that it has it. The other list may be out of sight, so the board has
to scroll under the finger, which may end the list that the row came from.

## Decision

**A `Board` has the lists, and each is `reorderable_on(board, name)`.** The name is a number, a case of an enum or an
id. `on_move(from, to)` gets a `Slot` for each, a list and an index in it, and the app takes the item out of one and puts
it into the other, while the finger holds it. As in one list, it is called for each row that is passed, and no order is
kept beside that of the app.

**The finger drags the copy, and not the row.** From the moment that a row is lifted the drag belongs to the overlay
which shows its copy. So it goes on when the row is gone. Each list has one overlay, and the one that has the row shows
the copy, built as its own rows are: a card is struck through as soon as it is over what is done.

**An item is known by its key.** A row that is built while an item has none, in whichever list, is that of the item, and
the copy goes on with it in the same frame. If none comes the copy stays under the finger as it last looked, for a
quarter of a second. Then the lists are asked for the key: it may be where nobody sees it, as in a list that is sorted.
If it is nowhere the item was deleted.

**The nearest list takes the row,** measured from the middle of the copy. The one that has it counts as 12 points
nearer, or a finger that trembles between two would have the row go to and fro. In the other list the row comes after each
one that it is more than half past.

**What the lists are in scrolls as well,** while the finger is within 56 points of its edge: up to 600 points a second,
or a page at a time if it is `paged`. The finger counts there and not the row, which may be nearly as wide as the screen.
A row that is lifted near an edge scrolls nothing until the finger goes there.

**A `drop_zone(board, name)`** is an element that takes what is let go over it. Nothing moves before that, and the copy
shrinks into it. `board.held_over()` tells which list or zone to light up, and whether there is a row in the hand at all,
for a trash can that is there only then.

**Screen readers** get "Move to the next list" and "Move to the previous list" beside "Move up" and "Move down".

### What it changes for one list

The overlay and the drag are of the list now, and not of each row, so rows are built with less: a list with rows to drag
takes 9% fewer instructions in a frame that scrolls, and 4% fewer in its first. The row in the hand is not used for
another item when it is scrolled out of sight. Lists that are `horizontal` are `reorderable` too.

## Alternatives Considered

- **To tell the app once, at the end,** as SwiftUI does since iOS 27. It gives the app a difference to apply. The lists
  would have to show a row that they do not have meanwhile, and an app that refuses a place would say so too late.
- **Any element that is dragged, and any that takes it,** as in Compose and on the web. It is more than a board needs,
  and less: who makes a board of it writes the gap, the scrolling and the landing. `drop_zone` is what is left of it.
- **To keep the old row until the finger lifts.** Its list would have an item that the app took out of it.
- **An element around the lists,** which would hear the drag. The handle is enough, and lets the lists be anywhere.

## Consequences

### Positive

- A board is one `Board` and a call for each list. The gap, the edges, the landing and screen readers come with it.
- A frame in which a card crosses three lists takes as much with 3,000 cards as with 300: 89,000 instructions on average,
  for the interface without its painting.

### Negative

- The copy is built again in each list, so what a card keeps for itself, such as whether it is open, begins anew.
- Lists that are not on the screen take nothing: a board of tabs needs a `drop_zone` on each tab.
- A row is not dragged to another app, as an iPad allows.

## Prior Art

- [Reordering items in lists, stacks, grids, and custom layouts](https://developer.apple.com/documentation/swiftui/reordering-items-in-lists-stacks-grids-and-custom-layouts),
  by Apple: several collections in one container, each with an identifier.
- [Multiple sortable lists](https://next.dndkit.com/react/guides/multiple-sortable-lists), of dnd kit for React: the
  item changes its list while it is over the other one, and an empty list has to take it too.
- [appflowy_board](https://pub.dev/packages/appflowy_board), a board for Flutter, which tells a move as two groups and
  two indices.
- [Drag and drop](https://developer.android.com/develop/ui/compose/touch-input/user-interactions/drag-and-drop) in
  Compose, for elements that take what is dropped on them.

## References

- [ADR-0086](adr-0086-rows-put-in-order-by-hand.md), [ADR-0064](adr-0064-rows-told-apart-by-keys.md), ADR-0098
- `crates/aratu-ui/src/reorder/carrier.rs`, `crates/aratu-ui/src/reorder/edges.rs`,
  `crates/aratu-ui/src/tests/board/random.rs`, `examples/samples/src/samples/board.rs`
