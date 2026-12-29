# ADR-0054: A layout engine in columns

**Status:** Accepted
**Date:** 2026-12-22, amended 2026-12-26
**Version:** 1.5

---

## Context

`aratu-ui` laid screens out with taffy 0.17. Mounting 1,000 tiles, in the suite of
[xplat-benchmarks](https://github.com/triniwiz/xplat-benchmarks) on a MacBook M4, spent 37.5 % of
the busy time of the main thread there. A style alone is 248 bytes, and the tree had its own copy
of the links between boxes, which the host kept too. It could not give memory back: the host built
another one each time a large screen left (ADR-0052). A change marks a box and all above it, and
what is marked is laid out again, whether or not the answers it gives its parent are others.

An app needs one thing of it: flexbox, with boxes out of the flow, limits, shares, ratios, wrapping
and baselines. taffy also has grids, blocks, floats and calculated lengths.

## Decision

**A crate of our own, `aratu-layout`, that does flexbox alone.** It depends on nothing. A box is 100
bytes of links, place and answers, and 56 of style, in two columns by the slot the host gives it.
The links are the only copy: `aratu-ui` asks the tree for parents and children.

**What few boxes say is apart** (version 1.2). Limits, insets, margins, a basis and a ratio are 60
bytes in a list, only for the boxes that say any of them, and the style of a box has its place
there. A box that says none is not asked: it is laid out as if they did not exist.

**Margins are those of CSS** (version 1.2). A fraction is of the width of the parent on all four
sides, an automatic one takes what is left of the room before the parent shares it, and one that is
less than zero pulls the box over its neighbors.

**Two walks.** Sizes are asked from the content up, and places are given from the top down. A box
keeps what it answered: its widest and narrowest widths, one within a room, and its height at two
widths. The items of a row are on a stack all boxes share, so laying out allocates nothing.

**The two are one where a box is as tall as its content** (version 1.3). To know its height is to
work out all that is in it, and to place that took the same work again. Who asks for the height says
whether it is most likely the one that the box gets, and then the children are placed along with the
answer. A box keeps the size that its children are placed for. Placing it with that size writes four
numbers, and with another one lays it out again. The ones that are asked as before are those that a
row stretches, or that grow or shrink in a column: the height of their content is seldom theirs.

A box can be asked about sizes that it does not get, by a window that changes. Those that were on
the screen are looked at once more at the end of the layout, and get their children back in place.

A baseline is asked of what is placed, for the size that the box may get, and the boxes around are
laid out again only if that moved anything (version 1.4). They were each time before, so rows by
their baselines, each the first thing in another, took twice the work for every row around them: ten
of them made 2,047 items and not 21.

Whether a height is given or is that of the content changes what a part of it is. A box knows if
anything in it asks for one, so all the others have places that hold for both.

**A change stops where the answers are the same.** A box that changed is asked again what it had
been asked. If it says the same, what is above it is not looked at, and it is laid out again alone,
in the size it has. The deepest go first, and each box once.

**A length that is not set is NaN**, and goes through sums and limits as one. A pair of lengths is
read as it is stored unless one is a part of the parent's.

**Everything is a whole number of pixels** (version 1.1, ADR-0080).

**A text is measured at the width it ends with**, never at one it was only thought to have. A box
that is in a content-sized one, and asks for a part of it, takes that part of the final size.

**taffy is the other opinion in the tests.** It is a dev-dependency: random trees have to come out
the same in both, and random changes the same as in a tree made anew.

Where the two differ on purpose, the trees of the comparison leave it out, and a test of its own
says what is expected:

| Rule | Here |
|---|---|
| A stretched box | is never smaller than its padding |
| A percentage in a parent sized by its content | is of the parent's final width, and heights follow |
| A limit of height in percentage | counts only when the parent's height is known |
| The basis of a flexible child | is not held to its own limits before the room is shared |
| A child that does not shrink | counts whole in the least width of its row |
| A box that scrolls across | asks for no more than its padding at least |
| Texts that shrink, in a centered row | wrap in the room there is |
| A child with a ratio, not stretched | takes its other side from the size it was flexed to |
| An automatic margin across a parent that is too small | is nothing, as in browsers: the box starts where the room does |
| A limit | is of the box, not of the box with its margins |
| A margin less than zero | counts whole in the size of a parent sized by its content |
| A box in a column that is too full | gets as low as what does not scroll in it (ADR-0119) |

## Alternatives Considered

- **taffy's algorithm over our columns**, through its low-level traits. It ends the second copy of
  the links, but not the cost of a box: the algorithm goes over a style of 248 bytes and a cache of
  nine answers for each.
- **Yoga.** What React Native uses, in C++: a toolchain more for each platform, a node behind a
  pointer, and a call across languages for each text measured.
- **Keeping only one answer of each kind.** Boxes that share a row are asked their height at two
  widths in the same layout, before and after they are flexed; each question would undo the other.
- **Comparing the place of every box after a layout** instead of asking again. It finds what moved,
  but only after everything was laid out.

## Consequences

Alone, 1,000 tiles of two texts, 3,002 boxes, MacBook M4, release:

| | taffy | aratu-layout |
|---|---|---|
| Making the boxes | 70 ns each | 20 ns |
| First layout | 646 ns each | 44 ns |
| One text changed, its size not | | 125 ns in all |

The suite's app on the same machine (macOS 26.6.2, 120 Hz, `ship`), medians of 4 rounds of 10,
interleaved, milliseconds; `layout` is the whole update of the frame, with elements and text:

| Size M | layout, taffy | layout | painted, taffy | painted |
|---|---|---|---|---|
| 1,000 tiles, mounted | 13.55 | 4.76 | 16.73 | 8.38 |
| 1,000 tiles, 100 more | 3.62 | 1.60 | 8.34 | 8.34 |
| Cards | 4.57 | 2.57 | 9.78 | 8.54 |
| Dashboard | 3.21 | 1.67 | 8.32 | 8.32 |
| A tree, mounted | 2.29 | 1.15 | 8.33 | 8.32 |
| The same, made narrower | 1.60 | 0.21 | 8.32 | 8.33 |
| The same, restyled | 1.89 | 0.68 | 8.32 | 8.32 |

A tree costs what it has, not how deep it is: 156 ns a box with every feature on, from 10 to 1,000
levels. Of 500,000 random trees, the 193,654 that keep to the rules both share came out the same. So
did three million with margins.

Placing children by the measure of a box took a third off the layout of 1,000 cards of four boxes:
from 3,780 to 2,500 instructions a card, counted one by one (2026-12-25). In random trees 100 boxes
deep, with every feature on, the items worked out for each box went from 1.39 to 1.22, and at worst
from 2.89 to 2.68. Children are placed 6 % more often, which costs half as much as an item.

With what few say apart, 7,000 boxes in rows of 7 take 173 bytes each instead of 215, and are laid
out in the same 0.30 ms. Margins on four boxes of each row add 0.07 ms: 18 ns for each.
`aratu-ui` has 279 lines less, and a stripped app 66 to 83 KB less.

It is ours to maintain: 1,000 lines whose rules are CSS's, where a mistake is a screen that looks
wrong. There is no grid; what needs one nests rows and columns.

Text is still asked for at up to three widths in one layout, when a row has to be wrapped.

## Prior Art

- [CSS Flexible Box Layout](https://www.w3.org/TR/css-flexbox-1/): how rows and columns are laid
  out.
- [Taffy](https://github.com/DioxusLabs/taffy), which laid out Aratu before this, and
  [Yoga](https://www.yogalayout.dev/), one of the alternatives above.

## References

- [ADR-0010](adr-0010-placing-only-what-layout-changed.md),
  [ADR-0052](adr-0052-slots-given-back-once-a-screen-left.md),
  [ADR-0080](adr-0080-layout-in-whole-pixels.md)
- `crates/aratu-layout/src/flow.rs`, `crates/aratu-layout/src/tree.rs`,
  `crates/aratu-layout/src/styles.rs`, `crates/aratu-layout/src/laid.rs`,
  `crates/aratu-layout/src/tests/laid_once.rs`, `crates/aratu-layout/tests/rules.rs`,
  `crates/aratu-layout/tests/margins.rs`
