# ADR-0064: Rows told apart by keys

**Status:** Accepted
**Date:** 2026-12-22
**Version:** 1.1

---

## Context

A row of a list shows an index. When an item is taken out, the row that showed it shows the next one,
and so does every row after it: all of them are written again, at once, in the places they had. A list
that takes an item in or out on both phones does something else. The item fades, the others close the
gap, and what is above the view does not move what is in it.

The rows are few and their items many, and nobody tells the list what changed: it hears that a count
or a signal it reads is another. The items of before are gone by then, as the app holds one list and
writes over it. An `each` has what it needs, as it builds every child from its own item (ADR-0013). A
list builds a row for whatever index it will show (ADR-0012).

## Decision

**A list may say what each index shows**: `keys(move |index| items.with(|items| items[index].id))`. A
mounted row keeps the key of what it shows. When what the list reads changes, the keys of the rows
mounted are looked for where they were, and then outward, up to 512 rows past either end. A row whose
key is there shows that index from then on. One whose key is not there leaves. If none of them is
there and the list has more than 512 rows more than before, as after a first answer of a server in
weeks, all of it is searched (version 1.1).

**The row is told before what is in it.** The effect that reads the keys is made with the list, before
any row, so it runs before theirs. It sets the index of each row that moved, and stills the scope of
each that leaves: what is written in it stays, and only what moves it goes on. A row that moved is
written once, with what it showed before, and one that leaves never shows its neighbor.

**A row springs, comes and leaves as any element does**, by `animate_layout` and `transition` on it
(ADR-0042). A row goes from how far down the box of the list it was to where it is, after layout,
measuring and scrolling had their say. The rows that a change brings into the window were never
mounted. One past the last row that stayed comes along with it from below, if the list had as many
rows there; one between two that stayed is new, and comes. The rows that stayed are the longest run in
the same order before and after, so an item that was dragged elsewhere does not take the others along.

**What is in sight stays.** Past its very top, a list scrolls by as much as the row at its top moved.
At the top, what comes in is pushed in, to be seen. If the row at the top left, the ones below come up
to it.

**Measured heights go with their rows** (ADR-0022), and the ones past the rows mounted by as much as
the last of those moved.

## Alternatives Considered

- **Telling the list what changed**, as `RecyclerView`'s `notifyItemRemoved` or `beginUpdates` of
  `UITableView`. A call that does not match the data is a crash on both. It is also one more thing to
  say, where a signal has the list already.
- **A diff of the whole list**, as `DiffUtil` and diffable data sources do. It needs both lists, and
  grows with them. What is not mounted cannot be seen to move.
- **An `each` in a scroll element**, which has all of this, for as many items as fit in memory with an
  element each.
- **Keys for every list**, by default the index. It would say of a list that lost an item that its
  last row left.
- **Keeping the keys of rows not mounted**, to know what was past the ends. A guess from the rows that
  stayed is wrong only for a row that goes from far away to the edge of the window, which then slides
  in instead of fading.
- **Showing a row that leaves with the item it had**, by asking the app to keep it. Stilling its scope
  asks for nothing.

## Consequences

Headless, MacBook M4, `--release`, medians of 200 changes near the top of a list of rows 51 points
tall, 860 in sight, with the frame that shows it:

| µs | Taken out of 1,000 | Put back | Of 100,000 | Put back |
| --- | ---: | ---: | ---: | ---: |
| With no keys | 9.6 to 11.5 | 9.2 to 11.3 | 16.2 to 16.5 | 16.1 to 16.6 |
| With keys | 13.7 to 15.4 | 7.4 to 8.1 | 19.9 to 20.5 | 13.8 to 14.1 |
| With keys, and rows that move | 18.5 to 19.3 | 11.7 to 12.0 | 25.0 to 25.3 | 18.1 to 18.5 |

Of 100,000, some 11 µs go to the write of the signal, which moves the items in the app's own vector.

A change asks for as many keys as there are rows mounted if they stay, a few dozen more when items
nearby changed, and up to 1,024 more when some row is not found. A list that got more than 512 rows
is asked for as many as come before those in sight, and for all if they are gone.

A row that leaves is not reused, and one more is built. Rows that spring have a layer each, and past
64 that move at once they are told frame by frame (ADR-0034). Two items with one key show one row.

What runs in a row that leaves stops before its `on_cleanup`, which waits until it is out of sight.

The random screens have a list of rows of three heights with keys, whose items are taken out, put in,
turned around and cut short while others are on their way. 700 of them with 40 rounds each were the
same at rest as screens mounted anew.

## Prior Art

- [`key`](https://react.dev/learn/rendering-lists#keeping-list-items-in-order-with-key) in React: an
  item is known by a name of its own, and not by its place.
- [The renderer of Vue](https://github.com/vuejs/core/blob/main/packages/runtime-core/src/renderer.ts):
  of the children that stay, the longest run in the same order is not moved.

## References

- [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md),
  [ADR-0019](adr-0019-reactive-list-counts.md), [ADR-0022](adr-0022-measured-list-heights.md),
  [ADR-0042](adr-0042-layout-animated-as-an-offset.md)
- `crates/aratu-ui/src/host/keys.rs`, `crates/aratu-ui/src/key_tests.rs`, `examples/tasks`
