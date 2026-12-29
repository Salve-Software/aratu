# ADR-0130: A page that gets lower is not laid out again

**Status:** Accepted
**Date:** 2026-12-26
**Version:** 1.0

---

## Context

On Android the app moves the keyboard (ADR-0044). Each step of the slide is a frame, and tells the app
how much of it is covered. A page that is padded by `safe_area` gets lower, and so does what scrolls in
it. All that was in there was laid out and placed again, though nothing of it moved: 760 instructions
for a box and 1,000 for a text, whatever was in sight. Half of that was the layout, which makes an item
of each child for another height. A third was `place`, which looks at the children of a box that has
another size (ADR-0010). The rest looked for the end of the content, and in the first step for the next
field, through the whole app.

A window that is resized, a bar that comes and a box that is stretched to a taller one beside it do the
same.

## Decision

- **A column that starts at the top holds at any height**, if nothing in it goes by its height: nothing
  grows, shrinks, takes the room with a margin, is held by the bottom or is a part of the height. What
  scrolls is such a column most of the time, as its children do not shrink (ADR-0119). The layout finds
  that out when a box gets another height for the first time (`flow/any_height.rs`), and notes it in
  the place of the height that the children were placed for. It costs nothing where a box is mounted,
  and no byte. Whatever has the box laid out again forgets it.
- **`place` leaves alone what is in it.** The tree tells that a box holds at any height. If the box is
  as wide as before, where it was, and nothing in it was touched, no child is looked at
  (`Reach::Outside`). Only a box that got another size asks, in a function of its own: the walk has more
  to remember than there are registers, and what is asked inside of it is paid by each element that
  moves. A first version did so, and 1,000 rows of an `each` that move took 0.5% more instructions.
- **A scroll element remembers where its content ends**, and works out how far it goes from that and
  its new height. What is asked before the next frame, as `ElementRef::frame`, looks for the end anew:
  the layout may be newer than what was remembered.
- **The next field is looked for only in what is around a field.**

A random test gives 4,000 trees one height after another. It compares each with a new tree, and with
what a host sees that looks only at what it is told of.

## Alternatives Considered

- **To note it when the children are placed.** They are all at hand then, but each box of each screen
  would pay for what few of them need.
- **Columns that hold only while all fits in them**, as one that does not scroll and is not full. It
  needs the height of the content with each box. Such a column has no more than a screen of children.
- **A page that stays as tall, with the keyboard over its end**, as `content_insets` does. It is the
  app that says what goes over the keyboard, and most say it with a padding.
- **Hidden tabs that wait with their layout until they show.** `ElementRef::frame` and `measure` would
  have to ask for it. With this decision such a tab costs 2,800 instructions in each step, or 15,000
  with 24 switches in it, against 37,000 before.

## Consequences

Instructions of the whole process in a release build on a MacBook M4, for one step of the keyboard over
a page in a `scroll`:

| | Before | Now |
| --- | ---: | ---: |
| Nothing else in it | 18,500 | 16,800 |
| 1,000 boxes | 774,800 | 16,700 |
| 1,000 texts | 1,015,100 | 16,700 |
| 1,000 boxes that have a pose | 2,175,500 | 570,700 |
| 1,000 shelves that scroll aside | 2,583,900 | 802,700 |

- What moves or is clipped by itself in the page is placed again, as its clip is that of the page: some
  550 instructions for each.
- To mount a box in such a page takes 2,630 instructions, and 3,030 before. The page is asked for the
  height of its content first, and then gets its own.
- A pane has 8 bytes more, 760, for where its content ends.
- A row that comes before 1,000 rows of an `each` and moves them all takes 2,327,700 instructions, without
  those of the system, and took 2,326,600.
- **A new length that goes by the height of what is around has to be in `goes_by_height_of`**, or its box
  keeps the size that it had. The random test finds it.
- What an app does for each height, as a page that pads its own content by the keyboard, is laid out
  as before.

## Prior Art

- [Inside Flutter](https://docs.flutter.dev/resources/inside-flutter): a layout that stops at a
  child that gets the constraints it had. Here it also stops where only the height is another one,
  and nothing in the box goes by it.

## References

- [ADR-0010](adr-0010-placing-only-what-layout-changed.md),
  [ADR-0044](adr-0044-the-screen-and-the-keyboard-together.md),
  [ADR-0054](adr-0054-a-layout-engine-in-columns.md),
  [ADR-0119](adr-0119-what-gives-way-in-a-line-that-is-too-full.md)
- `crates/aratu-layout/src/flow/any_height.rs`, `crates/aratu-ui/src/host/flush.rs`,
  `crates/aratu-ui/src/host/travel.rs`, `crates/aratu-ui/src/host/fields/order.rs`
