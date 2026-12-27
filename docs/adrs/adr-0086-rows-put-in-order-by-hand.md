# ADR-0086: Rows Put in Order by Hand

**Status:** Accepted
**Date:** 2026-12-24
**Version:** 1.0

---

## Context

In a list of tasks or of songs a row is held, dragged over the others and let go in another place.
Both phones have it in their lists: `UITableView` with `moveRowAt`, and `RecyclerView` with
`ItemTouchHelper`.

The rows of a list are only there near the visible area, they follow their items by key (ADR-0064),
and what they show belongs to the app. The row under the finger has to be over all the others and
over the bars of the screen, also while the list scrolls below it.

## Decision

**`reorderable(on_move)` on a list with `keys`.** A row that is held for half a second goes with the
finger. When it passes another, `on_move(from, to)` tells the app, which puts the item at that index
in its own data. The list changes as with any other change of the app, and the rows that make room
move by `animate_layout`.

**What goes with the finger is a copy.** The row stays where the list puts it, transparent, and a
second one of the same item is mounted over the app, with a shadow and the color that was behind the
row. It only moves by an offset, so a frame of the drag paints nothing. The copy follows the index
of the row, and is gone with it when the app deletes the item.

**The app may refuse.** It can put the item elsewhere, or leave it where it is, and the list shows
what there is. No order is kept beside that of the app, so there is none to give back at the end.

**A row is passed at 60% of its height,** in one direction for each move. At half, a finger that
trembles would have two rows change places again and again. Each row counts with its own height.

**Near an edge the list scrolls,** up to 900 points a second, faster the farther the row is over the
edge, and only while the place of the item is in sight: an app that keeps it there would lose its
row.

**`reorder_handle()`** has an element inside of the row take it at once. **Screen readers** get
"Move up" and "Move down" as actions of each row (ADR-0027).

## Alternatives Considered

- **The row itself goes with the finger.** It would be under the rows that come after it, cut by the
  list, and let go by the list once its place is out of sight.
- **A picture of the row,** as UIKit takes. It does not change while it is dragged, and it takes the
  memory of its pixels. A copy of the elements costs as much as mounting any other row.
- **The app is told once, at the end.** The rows that make room would be moved by an order that only
  the list knows, and an app that refuses a place would say so when it is too late.
- **One handler for the whole list,** which looks for the row under the finger. Rows would cost less
  to mount (2 µs each), and the copy would have to find its item by key whenever the list changes.

## Consequences

Every row has a layer of its own, because it may have to move. A list that is scrolled takes 377,000
instructions in a frame on macOS, where one with `keys` takes 239,000, and rows take 4.8 µs to
mount, not 2.8 (MacBook with an M4, some 15 rows in sight, `--release`).

The copy is mounted from the same closure as the row. State that a row creates for itself, such as
whether it is open, starts anew in the copy.

`on_move` is called while the finger moves, up to once a frame. An app that writes its order to a
disk should wait for the list to rest.

The names of the actions are in English.

## Prior Art

- [`tableView(_:moveRowAt:to:)`](<https://developer.apple.com/documentation/uikit/uitableviewdatasource/tableview(_:moverowat:to:)>)
  of UIKit, and
  [`ItemTouchHelper`](https://developer.android.com/reference/androidx/recyclerview/widget/ItemTouchHelper)
  of Android: the list moves the row, and tells the app to move the item.

## References

- [ADR-0027](adr-0027-an-accessibility-tree-from-the-elements.md),
  [ADR-0042](adr-0042-layout-animated-as-an-offset.md),
  [ADR-0064](adr-0064-rows-told-apart-by-keys.md)
- `crates/aratu-ui/src/reorder.rs`, `crates/aratu-ui/src/host/row_places.rs`, `examples/tasks`
