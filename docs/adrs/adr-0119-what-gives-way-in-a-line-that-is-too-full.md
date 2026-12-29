# ADR-0119: What gives way in a line that is too full

**Status:** Accepted
**Date:** 2026-12-26
**Version:** 1.0

---

## Context

An element kept the size of its content however full its row or its column was, as in Yoga. The
default of CSS had made a bar of 10 points disappear beside a grid that was taller than the window.

What it cost instead showed up in the first apps that others wrote (ADR-0118). The title of a `nav_bar`
ran on under the button to go back, because the one who wrote the component had forgotten to say
that a text may shrink. The same happens to each text beside an icon, to two halves with a gap
between them, and to what fills its parent next to a bar. A list that is in a `show`, in a column,
needed a `flex` on every box around it. Without one of them it was as tall as all of its rows: all
of them were mounted, and none could be scrolled to.

The compiler says nothing about any of it, and a test with short words passes. SwiftUI and Compose
give a text the room that there is, UIKit cuts it, and Flutter paints stripes over the end of the
row.

## Decision

**A size in points is kept, and everything else gives way**, when a line is too full and nobody said
otherwise:

- a text wraps, or ends with an ellipsis if it may have only so many lines;
- parts of the parent's size make room for the gaps between them and for what is beside them;
- what scrolls gets shorter, and with it each box around, down to what does not scroll in it.

A box with a ratio keeps its size, and so does all that is in a box that scrolls along the line.
`.shrink(factor)` says it for one element. With 0 it never gives way, as a `button` does not.

How much each gives is what flexbox says for a factor of 1, and no less is left than flexbox leaves:
a text keeps its longest word whole. **A word of more than 200 points is not one**, it is an address
or the name of a file, and is broken where there is no room for it. So much is left in a row beside
an icon on the smallest phone. A shorter word runs out of its box as before: a "128" in a badge that
is a point too small for it looks right that way, and in two lines it does not.

**Nobody pays who has room.** A line adds up the sizes in it, as before, and only one that is too
full asks its boxes how much they give. The least height of a box is found by going down to what
scrolls in it. It is kept until the end of that layout, since each box around asks for it again, and
not with the box, which would be 8 bytes more for all of them.

## Alternatives Considered

- **Shrink by 1 for all, as in CSS.** Every bar, icon and avatar with a size has to say that it
  keeps it, and what forgets it looks right until the content is long.
- **Only texts give way.** A title over a subtitle, in a column beside an icon, is as common as a
  text alone.
- **In the order of the children, as in Compose.** The first text takes all, and the time at the end
  of the row gets nothing.
- **The widest one first**, about as in SwiftUI. It looks better with a title beside two short
  words, which may wrap now. It would be a second algorithm beside that of flexbox, and
  `.shrink(0.0)` on the short text says the same.
- **Any word is broken once nothing else gives way.** It was tried. A caption of one long word in a
  box with a height went on in lines below the box, over the next one.
- **A warning in development.** It explains what goes wrong, and it has to be seen.
- **A line in the documentation.** There was one for lists. It is not needed anymore.

## Consequences

Two of the 3,582 tests had to change: a part of a height had no room left, and a word of 266 points
was in a box of 100. 133 screens of the examples, all that their buttons open, are the same to the
pixel. Mounting 100 cards takes 7,540 instructions each, where it took 7,560, and rows of two texts
33,310 as before (MacBook M4, release, counted one by one).

- In a row whose width is animated below that of its texts, these wrap anew in each frame. They were
  cut before. `.shrink(0.0)` on the text brings that back.
- A change in a box of a column that is too full has the column laid out again, also if the box
  stays as tall. With `.flex(1.0)` on what scrolls the column does not ask, and the change stops
  there.
- taffy, the other opinion in the tests, keeps every box in a column as tall as its content. Trees
  in which one gets lower are left out: 193,654 of 500,000 can be compared now, and came out the
  same. Changed trees are compared with new ones for all of it, in 600,000 stories.
- Whoever comes from React Native finds a text that wraps where it ran out of its row.

## Prior Art

- [Automatic minimum size](https://www.w3.org/TR/css-flexbox-1/#min-size-auto) in CSS Flexible Box
  Layout: how small a box may get.

## References

- ADR-0012 (scrolling), ADR-0054 (the engine), ADR-0118 (agents)
- `crates/aratu-layout/src/flow/least.rs`, `crates/aratu-layout/tests/too_full.rs`
