# ADR-0090: Rows used again by their kind

**Status:** Accepted
**Date:** 2026-12-28
**Version:** 1.1

---

## Context

A list mounts only the rows near sight, and one that scrolls out of it shows another item: its index
is a signal, and what reads it changes (ADR-0019). That is cheap while all rows are alike. In a feed
with headers, messages and pictures any row took any item, so a message that had to become a header
closed one `show` and opened another, and what was in it was built again. UIKit and Android never do
that: a cell is taken from the pool of its own type.

It costs more in a layer over nodes (ADR-0088). There what is in a row is a tree of React, which
takes the old one apart and makes the new one.

## Decision

**`kinds` tells the kind of each row, and a row is used again for its own kind only.** It is a
function of the index, as `keys` is, and is read as one: a signal in it is followed. The list asks
for the kinds of the rows near sight and as many again on each side, and asks again once it goes
past them, so most frames ask nothing.

The rows out of sight are the pool. A row that comes takes one of its kind among them, and is built
when there is none. The others stay mounted out of sight until their kind comes again. When the item
that a row shows changes its kind in place, the row goes if no other item near sight can take it.

`section_list` tells headers from items by itself.

**Rows that go end before the ones that come are built.** With nodes that outlive their row
(ADR-0088), what a row had is there already when the next one asks for it.

**A row that is given another item does not go to it from the last one.** What followed the item with
`spring` or `sprung` is there at once, and so is what a `show` or an `each` of the row adds or takes
away. This holds until the end of the frame, so also for what follows a size that is measured then.
Without it a switch slid as its row came into sight, because the item before it was off. A signal that
was made outside of the row still moves, as the line under the title of the section in sight, and an
`animate` plays, for what an app wants to see each time.

## Alternatives Considered

- **A closure to build each kind**, given with the list. The closure that builds a row gets its
  index and may do that by itself, and a kind that is only known with the data would need a table.
- **A limit for the rows of each kind that wait.** They are as many as were in sight at once, which
  is what the pools of UIKit keep too.
- **Guessing the kind from what a row builds.** It is known once it is built, which is what this is
  to spare.
- **Leaving it to the app to put a row back**, as UIKit and FlashList do. It is forgotten easily, and
  seen only while somebody scrolls fast.

## Consequences

A `section_list` with a header every nine rows, scrolled by 40 points a frame, with what is in a row
in two `show`, one for each kind. Medians of 5 runs of 650 frames in turns, no window, MacBook M4:

| | Any row for any item | By kind |
| --- | ---: | ---: |
| Mean of a frame, µs | 5.3 | 5.1 |
| Slowest frame in a hundred, µs | 12.9 | 9.7 |

- What is gained is the time to build what is in the row, so it grows with the row: here a header
  has 3 elements and a message 6.
- A list keeps a few more rows mounted: those of the kinds that are not in sight.
- A list with many kinds that seldom come again mounts one row for each of them, as with any pool.

## Prior Art

- [`dequeueReusableCell`](<https://developer.apple.com/documentation/uikit/uitableview/dequeuereusablecell(withidentifier:)>)
  of UIKit, and
  [`getItemViewType`](https://developer.android.com/reference/androidx/recyclerview/widget/RecyclerView.Adapter)
  of Android: cells used again by their kind.
- [`prepareForReuse`](<https://developer.apple.com/documentation/uikit/uitableviewcell/prepareforreuse()>)
  of UIKit and [`useRecyclingState`](https://shopify.github.io/flash-list/docs/recycling) of FlashList:
  what an app calls there for a row to forget the last item.

## References

- [ADR-0019](adr-0019-reactive-list-counts.md), [ADR-0064](adr-0064-rows-told-apart-by-keys.md),
  [ADR-0088](adr-0088-elements-changed-by-hand.md)
- `crates/aratu-ui/src/host/row_kinds.rs`, `crates/aratu-ui/src/host/rows.rs`,
  `crates/aratu-ui/src/host/another_item.rs`
