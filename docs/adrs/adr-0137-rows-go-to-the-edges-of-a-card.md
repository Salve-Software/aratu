# ADR-0137: Rows go to the edges of a card

**Status:** Accepted
**Date:** 2026-12-27, amended 2026-12-28, 2026-12-30 and 2026-12-31
**Version:** 1.2

---

## Context

`card()` has a padding of 16 points and `list_row()` one of its own, so that a row in a card had both: its
words began 32 points from the edge, a press lit a box inside of the card, and there were 12 points
between two rows. `.padding(0.0).gap(0.0)` and a `separator()` between the rows put that right. Nobody
knows it from the names: some of the trial apps (`docs/benchmarks/2026-12-26-agents.md`) were left as they
came, and one had `.padding_horizontal(0.0)` on the row, which looks right until the row is pressed.

The settings of iOS and Android both have rows from edge to edge in a round box, and on iOS a line between
two of them that begins at the words. What is no row, such as a title or a button in the same box, has a
padding.

A row cannot take the padding away by itself. Which one is the first and which the last changes while
some of them come and go, and an `each` or a `show` gives its rows later.

## Decision

**The layout knows of children that go to the edges.** `Tree::join` says it of a node, in two bits beside
those of its margins. In a column such a child covers the padding at both sides, the one above it if it is
the first child that is there, and the one under it if it is the last. Two that touch have no gap. All of
it is a margin below zero, which the layout works out where it reads the margins of a child. The description
of an element says it in one byte, so a box that says nothing pays two comparisons with zero.

**A row goes to the edges wherever it is**, and not only in a card: in a page, in a column of an app. Its
own padding at the sides becomes no less than the one that it covers, for its words to stay in line with
the rest. `.edge_to_edge()` says the same of any element, such as a photo at the top of a card.

**A card gives each row a line**, at its top, from where its words begin, in the color of the border of the
card. **The layout shows it only while another row is right above**, as it knows which ones touch. So there
is none over the first row, whichever that is now, none under a title, and none beside a `separator()`:
cards that were put together by hand look as they did.

**A column that draws nothing lies as what it shows.** So rows in the `column()` of a helper, in a `show` or
in a `one_of` come out as those that the card was given itself. It is asked again when something in it
comes, goes or is hidden.

Such a column covers the padding above it if its first child does, the one under it if its last one does, and
the sides if any does (version 1.1). What else is in it is lent the padding at the sides, so it stays where it
would be in the column around. Before that a single text kept the whole column in the padding, and a row
jumped by 16 points as a bar with the progress of a download came under it.

The padding of a row in such a column grows as that of one in the column around, also in a `show` or an
`each` of it (version 1.2). The column knows that padding only once it is put in another, so the rows that
it has by then wait for it, and the others read it as they are made. Before that the words of a row in the
column of a helper began at the edge of the screen.

The column around says its padding once all of it is described, so one that is set after its children counts
too. By then it is also known whether its rows cover that padding at all: a column that is reversed, that
wraps, or whose padding follows a signal keeps them in it, and they do not get it twice.

What is out of the flow, such as an absolute column or an `overlay`, takes no padding of the columns around.
A `show` with a padding of its own gives it to its rows wherever it is, also in a row or a reversed column.

**A padding that follows a signal is not covered.** It is the notch or the status bar of a phone, and what is
under those cannot be read. What scrolls keeps the padding above and under its content in any case.

## Alternatives Considered

- **A card without a padding.** Then each title, text and button in one needs its own, and a card of texts
  is the most common one.
- **`card_of(rows)`, or a `section`.** One more name to know, for what everybody writes with `card()`, and a
  card with a title and some rows would need both.
- **A margin below zero that the row sets.** It needs the padding of the card, and to know that it is the
  first or the last one. In the description of a card that is not known yet, as rows come later.
- **To take the padding of the card away once it gets a row.** The title over the rows would lose it too.
- **To tell of it**, as a mistake in development or by the explorer. Each app would then have the four
  calls that it needs now.

## Consequences

- `card().child(row).child(row)` is right as it is written, also with `each`, `show`, `swipeable` and
  `context_menu`. The gallery and `examples/services` lost the function that put lines between rows.
- **Apps change their look** where a row was in a padding that was not zero: it is wider, by twice the
  padding, and its words are where the other words are.
- What it costs, in instructions to make one of 200 in a page (`proc_pid_rusage`, Apple M4, built with
  `--profile ship`):

  | | before | now |
  |---|---|---|
  | a box | 1,646 | 1,604 |
  | a row with one text | 19,021 | 16,840 |
  | a row with two texts | 25,039 | 25,404 |
  | a card of three rows, with a `separator()` between them by hand | 61,194 | 56,126 |
  | a card of three rows as it is written | 53,782, without lines | 58,969 |

  To go to the edges takes 360 of them. Rows with one text are cheaper as they have one element less now, and a
  box is, as its margins are not worked out anymore. A line is an element, as a `separator()` is.
- The first try had the line of the first row lie on the border of the card, which has its color. A picture
  showed it go on over the round corner.
- A row whose padding follows a signal keeps it, also where it is less than that of the card.
- Nodes that are changed by hand cover the padding, but their own does not grow and no line is drawn.
- A row that grows after it was put in the layout is styled again, once (version 1.2).
- 20,000 random trees are laid out as the same ones with their margins written out, and 4,000 that change
  in twelve steps as new ones. 20,000 random cards lie as the same ones without the columns in them, and
  4,000 that change by what an app does to them as new ones (version 1.1).
- What version 1.1 costs, in instructions of the layout for one of 300 cards, each with three rows of two texts
  (`Tree::compute`, Apple M4, release build):

  | | before | now |
  |---|---|---|
  | rows that go nowhere | 11,227 | 11,235 |
  | rows that go to the edges | 14,250 | 14,288 |
  | the same in a column of their own | 15,198 | 15,239 |
  | with a text in that column too | 15,438, all in the padding | 17,108 |

  The first try had 11,346 in the first line. A closure in a closure kept the compiler from seeing that the
  layout does not change the list of nodes, and it was read again after each call.

## Prior Art

- [`UITableView.Style.insetGrouped`](https://developer.apple.com/documentation/uikit/uitableview/style-swift.enum/insetgrouped)
  and [`separatorInset`](https://developer.apple.com/documentation/uikit/uitableview/separatorinset) of
  UIKit: rows from edge to edge in a round box, and lines that begin at the words.
- [Margins](https://drafts.csswg.org/css-box-4/#margins) in CSS, which may be less than zero.

## References

- [ADR-0054](adr-0054-a-layout-engine-in-columns.md), [ADR-0080](adr-0080-layout-in-whole-pixels.md)
- `crates/aratu-layout/src/styles.rs`, `crates/aratu-layout/tests/joins.rs`, `crates/aratu-layout/src/tests/groups.rs`,
  `crates/aratu-ui/src/element/edges.rs`, `crates/aratu-components/tests/controls/cards.rs`
- `List` with `listStyle(.insetGrouped)` in the documentation of Apple, and `ListItem` in Material 3
