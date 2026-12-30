# ADR-0163: Grids Are Lists With Columns

**Status:** Accepted
**Date:** 2026-12-30
**Version:** 1.0

---

## Context

Photos, products and emoji are shown in a grid, often thousands of them. Aratu had none. A list with a line for each row
and a few cells in each line was the way, as in the `gallery` example.

A list knows its rows by key (ADR-0064), and a line has none. An item that comes or goes moves each one after it into
the next cell, so all cells become those of other items: images are shown anew, nothing moves to its new place, and what
a cell keeps for itself is another one's. Such a grid cannot be put in order by hand either. And the number of columns
depends on the width, which a list only knows once it is laid out.

## Decision

**Any list has `columns`.** `list_of(photos, |photo| photo.id, photo_cell).columns(3)` puts its rows side by side, and
`columns_at_least(110.0)` as many as fit if each has that width. There is no other element for it: what lists do is for
grids too, as `position`, `near_end`, `anchored`, `horizontal`, `sticky_headers` and `reorderable`.

**A cell is a row of the list.** It has the index and the key of its item, and is built, used again and moved as rows
are. The list goes on counting items. Only its heights are of lines, and tell for each item the line that it is in,
where that starts and how tall it is. A list without columns has no lines, and pays for none.

- A cell is given its width, and starts at an offset. So one that is used again in another column is moved, and laid out
  again only if that column is a pixel wider.
- The width is shared in whole pixels. The first columns get those that are left, so that there is no seam between two
  cells and none on top of the next.
- A line is as tall as the tallest cell in it, among those that are built, and measured as the rows of a list are.
- When the width changes, the cells get their new one, and the lines another number of cells, before a frame is seen.

**A header takes a whole line.** Those that `headers` tells of (ADR-0164) are as wide as the list, and the next cell
starts a line. For each header the list knows its line, and finds the rest from the last one before it.

**Cells move across and down at once** as others come and go, by `animate_layout`, and one that is held goes with the
finger both ways. It takes the place of the cell that its middle is in, once that is 10% inside of it.

**TalkBack is told of rows and columns,** and reads the place of a cell from them.

**An app without a grid has none of this in it.** Where a list does something else for cells, it goes by a table of
functions, and only `columns` names that table. So the linker leaves both out of an app that never calls it.

## Alternatives Considered

- **A `grid_of` beside `list_of`.** It would need each of the methods of a list again, or be a list under another name.
- **Lines that are built as a whole**, with cells that know their items by key inside. A cell cannot go from one line to
  the next without being built anew, and it is what an insertion does to each line.
- **All cells as wide as each other**, with what is left between them, as `UICollectionViewFlowLayout` does. A grid
  without gaps has a seam then.
- **Cells as tall as their line**, as in the grid of CSS. They would be laid out twice, and a line could not become less
  tall again without a third time. A cell that wants it is given a height.
- **Cells under the shorter column**, as on a wall of notes. Where a cell is depends on all before it, which are not
  built. For a few, `arrange` does it: `aratu docs wall`.

## Consequences

### Positive

- A grid of 10,000 cells in three columns opens with 1,030,000 instructions, and lines made by hand with 1,075,000. A
  frame that scrolls takes 8,000 and 7,600, as three cells are moved where one line was. Both are for the interface
  without its painting.
- The `gallery` example has no arithmetic of lines and columns any more.

### Negative

- All columns are as wide as each other, and a cell takes one of them or the whole line.
- Cells of a line that are not as tall as the tallest leave room below them.
- What a list measured of its lines is less right once an item came or went, as the lines have other cells then. Those
  in sight are measured in the same frame.

## Prior Art

- [LazyVGrid](https://developer.apple.com/documentation/swiftui/lazyvgrid) and
  [`GridItem.Size.adaptive`](<https://developer.apple.com/documentation/swiftui/griditem/size-swift.enum/adaptive(minimum:maximum:)>)
  of SwiftUI: as many columns as fit, of at least a width.
- [Lazy grids](https://developer.android.com/develop/ui/compose/lists) of Compose, with `GridCells.Fixed`,
  `GridCells.Adaptive`, and `GridItemSpan(maxLineSpan)` for what takes a whole line.
- [`UICollectionViewFlowLayout`](https://developer.apple.com/documentation/uikit/uicollectionviewflowlayout) of UIKit.
- [`repeat(auto-fill, …)`](https://developer.mozilla.org/en-US/docs/Web/CSS/Reference/Values/repeat) of CSS, on MDN.

## References

- [ADR-0064](adr-0064-rows-told-apart-by-keys.md), [ADR-0022](adr-0022-measured-list-heights.md),
  [ADR-0162](adr-0162-rows-that-go-to-another-list.md), [ADR-0164](adr-0164-headers-of-any-list.md)
- `crates/aratu-ui/src/heights.rs`, `crates/aratu-ui/src/heights/cells.rs`, `crates/aratu-ui/src/host/measure.rs`,
  `crates/aratu-ui/src/tests/grid.rs`, `examples/samples/src/samples/album.rs`
