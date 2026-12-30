# ADR-0164: Headers of Any List

**Status:** Accepted
**Date:** 2026-12-30
**Version:** 1.0

---

## Context

The headers of a `section_list` stay at the top while their section is there (ADR-0049). It is given the height of each
row, and its sections do not change. The lists of an app are mostly others: people by their first letter, messages by
day and photos by month come from a server or a database, change while they are seen, and have rows that are as tall as
what is in them. They are made with `list_of`, which had no headers.

## Decision

**A list is told which rows are headers:** `list_of(entries, key, entry_view).headers(|index| …)`. The closure is asked
for each row whenever the list changes, with an index that is there, so it reads `entries[index]` without a check. A
header is an entry among the others, with a key of its own, and the app decides what comes before what.

What the list does with them:

- `sticky_headers()` keeps the last one that went by at the top, as it did for a `section_list`, which is made of the
  same parts now.
- A header takes a whole line of a list with `columns` (ADR-0163).
- A row that showed a header is used again for headers only, as if `kinds` had said so.

**The copy at the top follows its item by its key.** It is another row, built by the same closure, and has an index that
others change. As items come and go it gets the new index in the same step as the rows, before any of them reads the new
items. If its item is gone, so is the copy, and the header before it takes its place.

**The copy measures its header.** In a list that measures its rows, the one with the header may be far above and never
have been built, as after a jump to the middle. The copy has the same content and the same width, so its height is that
of the row. Once the row is there it tells of itself, as one of the two may have been opened by a tap.

**An app without them has none of this in it.** Only `sticky_headers` names the functions that copies need, as `columns`
does those of cells.

## Alternatives Considered

- **A list of sections, each with a header and its items**, as `SectionList` takes. It has two levels where the data of
  most apps has one, and items would go from one list to another as they change their section.
- **Headers made by the list wherever a value changes**, such as the month of a photo. It is short, and hides the keys
  and the indices of rows that the app did not give. `chunk_by` of a slice does it in a line.
- **A header as an element over the list.** It would change at the frame in which the next one comes, and be there twice
  before that (ADR-0049).

## Consequences

### Positive

- Any list has headers that stay, also one that measures its rows and one whose items change.
- A copy that shows a header of another height is as tall as that. The one of a `section_list` kept the first height.

### Negative

- All rows are asked for at each change of the list. Each takes 150 instructions, so 10,000 take 1.5 million, as many as
  the first frame of a screen.
- Headers stay at the top only, not at the start of a list from left to right.

## Prior Art

- [`SectionList`](https://reactnative.dev/docs/sectionlist) of React Native, with `stickySectionHeadersEnabled`: a
  header stays until the next one pushes it off.
- [`stickyHeader`](https://developer.android.com/develop/ui/compose/lists) of Compose, an item among the others.
- [`PinnedScrollableViews`](https://developer.apple.com/documentation/swiftui/pinnedscrollableviews) of SwiftUI, for the
  headers of the sections of a lazy stack or grid.

## References

- [ADR-0049](adr-0049-headers-that-stay-at-the-top.md), [ADR-0064](adr-0064-rows-told-apart-by-keys.md),
  [ADR-0022](adr-0022-measured-list-heights.md), [ADR-0163](adr-0163-grids-are-lists-with-columns.md)
- `crates/aratu-ui/src/host/pinned.rs`, `crates/aratu-ui/src/host/keyed_rows.rs`,
  `crates/aratu-ui/src/tests/headers.rs`, `examples/samples/src/samples/album.rs`
