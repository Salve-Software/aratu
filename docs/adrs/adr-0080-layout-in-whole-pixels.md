# ADR-0080: Layout in whole pixels, and layers written from their corner

**Status:** Accepted
**Date:** 2026-12-24
**Version:** 1.0

---

## Context

An element that moves on a spring has layers of its own, and a backend moves a layer without drawing
it again (ADR-0009, ADR-0078). When the layout moved the element, though, it was drawn again. Two
things made it another picture:

- **What it holds was written where it was in the page.** Its boxes and glyphs had coordinates of
  the page, all of which changed with its place, although the layer could have moved instead.
- **It was not always as large.** The layout worked in points, and the edges of each box were
  rounded to pixels at the end (ADR-0010). At 2.625 pixels a point, the density of a Pixel and of
  most Android phones in one form or another, a box of 66 points is 173.25 pixels: 173 or 174, by
  where it is, and what is in it may be one pixel aside.

Sixty cards that are shuffled every 0.8 s drew 1.0 to 1.7 million pixels at each step on Android, in
sixty new buffers. That took 25 to 35 ms on the emulator, so the screen went to Vulkan.

## Decision

**A layer is written from the corner of the element it moves with.** `Pane::corner` is where that
element is in the page, and part of the placement of its layers. What is in the element keeps its
coordinates when the element goes elsewhere, so the scene has one offset to tell and nothing to
write. The content of a scroll element is written from its corner too: a list under a banner that
opens moves as one.

**The layout works in whole pixels.** `Tree::compute` gets the pixels to a point, and every length
is rounded where the layout takes it: sizes, paddings, gaps, limits, insets, what a text asks for,
which is rounded up. A length that is not zero is one pixel at least. Shares of a line are rounded
so that the last one ends where the line does. Compose and Views do the same. A box is as large, and
what is in it at the same distances, wherever the box is.

**A line takes as many boxes as an app works out that fit.** Five boxes of a fifth of the width may
be 3 pixels wider than the line once each is rounded. A line that breaks counts what its boxes, its
gaps and its paddings were rounded by, and lets them pass by as much and a pixel more. Boxes as wide
as their content get none of it, for a text that is a pixel short breaks in two.

**The rows of a list keep their exact places.** An app may work out where row 10,000 is, and a
quarter of a pixel each would be 19 rows by then. A row starts at the pixel nearest to its place and
ends where the next one starts, so rows of 48.3 pixels are 48 or 49 tall.

## Alternatives Considered

- **Rounding what is in an element from its own corner**, with the layout in points. The element is
  the same picture everywhere, but it no longer ends where its neighbor starts: rows of 48.3 pixels
  that touch would show a line of the page between some of them.
- **Keeping a buffer for each fraction of a pixel** an element was drawn at. It takes memory for
  pictures that nobody can tell apart.
- **Frames relative to the element with the layer**, in all of the host. Moving an element would not
  even visit what is in it, 13 ns a box. Thirty-five places in the host read frames as places in the
  page; the scene has seven that write.
- **Lengths rounded once, as they are set.** A window can go to a display of another density, and
  the exact ones are needed again.

## Consequences

- A card that changes places writes nothing in the scene, at 1, 2, 2.625, 2.8125, 3 and 3.5 pixels a
  point (`cards_that_change_places_are_not_written_again_at_any_density`). A shuffle on Android
  draws what fades in or out and nothing else. All backends get it: Core Animation has a position to
  set where it had two layers a card to change.
- Boxes with the same length have the same size on the screen, which they had not.
- The first layout of 1,000 tiles takes 42 ns a box, from 34 (MacBook M4). Moving a page of 10,000
  boxes in one layer takes 289 µs, from 277, and one of 2,000 texts 178, from 158.
- A box is up to half a pixel away from its length, and a page of many adds that up.
- 300,000 random trees come out the same as in taffy at 1,024 pixels a point, where rounding does
  not matter, and changes as in a tree made anew at 1 to 3.5. 1,500 random screens changed 30 times
  look as if mounted anew.
- An app that adds up lengths of its own to fill a line gets a line that is up to a pixel for each
  box too long. It is cut or shrunk by as much.

## Prior Art

- [`Constraints`](https://developer.android.com/reference/kotlin/androidx/compose/ui/unit/Constraints)
  in Compose: a layout that counts in pixels.
- [Point scale factor](https://www.yogalayout.dev/docs/getting-started/configuring-yoga#point-scale-factor)
  in Yoga: a layout in points, whose edges are then rounded to pixels.

## References

- [ADR-0010](adr-0010-placing-only-what-layout-changed.md),
  [ADR-0042](adr-0042-layout-animated-as-an-offset.md),
  [ADR-0054](adr-0054-a-layout-engine-in-columns.md),
  [ADR-0078](adr-0078-android-screens-as-surfaces.md)
- `crates/aratu-layout/src/grid.rs`, `crates/aratu-layout/tests/pixels.rs`,
  `crates/aratu-ui/src/host/panes.rs`, `crates/aratu-ui/src/heights.rs`
- [Cards that change places, on phones](../benchmarks/2026-12-21-phones-cards.md)
