# ADR-0115: Paddings and Gaps as Fractions

**Status:** Accepted
**Date:** 2026-12-26
**Version:** 1.0

---

## Context

A width, an inset or a margin could be a part of the parent's. A padding and a gap were points and
nothing else, where CSS has `padding: 5%` and `gap: 10%`.

A box reads its padding several times in one layout, and all boxes do. So the way in which those of
a few are found has to cost the others nothing.

## Decision

**`Side` has the four paddings and the two gaps**, and `Element::length` takes them as any other
length. The rules are those of CSS:

- A padding is of the width of the parent, on all four sides, as a margin is.
- A gap is of the room in the element itself: `ColumnGap` of its width, `RowGap` of its height.
- What is not known yet counts for nothing: a padding in a parent as wide as its content, or a gap
  between rows where the content makes the height.

**The style has points, and what the app said is apart.** The column of styles keeps the padding
and the gaps in points, for what they were last of. Who reads them asks nothing. The few nodes that
say fractions have what they said in a map, and that is where the points come from.

**Boxes with any of them in take a way of their own.** A byte of each node already sent those with
rules (ADR-0095) elsewhere. The same byte sends the ones that have to pad a child, or to work out a
gap. All others ask what they asked before.

**The box around pads what is in it** once it knows its own width, before it measures or places it.
With another padding, what the child had answered is forgotten. Rules of the app do the same with
`Children::resolve_padding` and `resolve_gaps`, and a child that they do not pad has no padding.

## Alternatives Considered

- **Paddings as all the other lengths**, resolved where they are read. It is less code, and a page
  of cards took 3% more instructions to mount.
- **To ask each child whether it has a fraction**, before it is measured: 0.6% more.
- **Points in a column apart from the style**, so that a style never changes in a layout: 1.7% more,
  for a second address to work out at each read.
- **To pad children while the parent looks for its own width**, by a guess. Nested boxes were each
  measured with the guess and with the width, twice the work for each level.

## Consequences

- Pages without them are not slower. Instructions, counted one by one on a MacBook M4, before and
  after: a card takes 3,089 and 3,025 to describe, 7,858 and 7,861 to mount, and a frame in which
  one signal moves a page 4,591 and 4,587. A page of 800 boxes by rules of an app takes 264,314 and
  264,132 to lay out.
- Pages with them take more, for a box is measured again once its padding is known. To lay out 1,000
  rows padded on all sides takes 106 µs and not 85, with three boxes in one another 460 and not 207,
  and 10 rows of 30 levels 94 and not 23. A text that changes in them takes as little as before.
- A box as wide as its content does not count them, so that content may wrap once it is padded. It
  is so in browsers. Chrome lays out the 14 cases that we compared as we do, and WebKit 13: it gives
  no gap of a fraction to an item of a column with a given height. taffy leaves out such a padding
  in a row, so the random trees are not compared there.
- The gap of a `list` as a fraction counts for nothing, for the places of its rows are worked out
  from points.
- What is in a box may move while the box stays as large and did not change. That was already so
  with a part of a height, and nobody painted it anew: ADR-0010, version 1.4.

## Prior Art

- [Paddings](https://drafts.csswg.org/css-box-4/#padding-physical) and
  [gaps](https://drafts.csswg.org/css-align-3/#gap-percent) in percent, in CSS.

## References

- [ADR-0010](adr-0010-placing-only-what-layout-changed.md),
  [ADR-0054](adr-0054-a-layout-engine-in-columns.md),
  [ADR-0095](adr-0095-children-laid-out-by-rules-of-the-app.md)
- `crates/aratu-layout/src/said_spaces.rs`, `crates/aratu-layout/src/flow/fractions.rs`,
  `crates/aratu-layout/tests/spaces.rs`
