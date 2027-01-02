# ADR-0024: Absolute elements paint in one overlay per pane

**Status:** Accepted
**Date:** 2026-12-20, amended 2027-01-01
**Version:** 2.3

---

## Context

A scene layer draws all of its quads and then all of its glyphs (ADR-0002, ADR-0007). Inside one
pane, content in the flow keeps that order: backgrounds first, text over them. That is also the
order CSS gives to blocks in the flow of one stacking context, and it is right as long as nothing
in the flow covers text that came before it.

Badges, unread dots, floating buttons and scrims do cover what comes before them. Placed in the
flow's layer, their quads would paint under the text they are meant to hide. Opening a pane per
covering element, as `offset` and `opacity` do, costs a scene layer and a draw call each: a
column of 1,000 cards with a badge would become 1,000 layers.

Such elements also cover each other: a card over a card, a caption over a photo, one avatar over the
next. In one layer the text of the lower card showed through the upper one, and a picture hid the
box that was put over it. Until version 2.0 it was so.

## Decision

`absolute()` sets taffy's `position: absolute` and paints the element in its pane's overlay: one
more pane made on the first absolute element and shared by all the others in that pane.

- The overlay takes the offset, clip and opacity of its pane. A badge in a scrolling list moves
  with the list and is cut by it.
- The overlay stays above everything the pane paints in the flow, including panes opened inside
  it later: `top_of` leaves the overlay out when finding where the flow's next layer goes, as it
  already did for the scroll indicator. The indicator stays above the overlay.
- `show` and `each` have no overlay. An absolute element inside them goes to the one of the pane
  around, so a menu covers what comes after it also when it comes later.
- Every element is `position: relative` in taffy, as in React Native, so an absolute element is
  placed against its parent's padding box rather than against the nearest positioned ancestor.
- The overlay is closed with its pane. Removing the last absolute element leaves it empty.

**A pile has a layer for each level** (version 2.0, `host/floats.rs`). A *float* is an element that
may cover others: an absolute one, one that `top`, `left`, `right` or `bottom` shift, and one with
boxes inside a picture. Floats paint in the order of the tree, whenever they were mounted. They
share the overlay's layer until one covers another. That one goes up a level, and each level has one
layer:

- After a layout that moved a float, the areas of the floats of its overlay are swept once for the
  ones that overlap. When none do, that is all, and nothing asks for their order.
- A float is a level above each float that it overlaps and that comes before it, or on the same
  level if its layer already paints it above: letters over boxes, or a float with layers of its own.
- One with something inside that needs a layer, as a scroll element or a text field does, has a pane
  of its own, whose layers move together. If it has a motion it may be anywhere, so it counts as
  over all that come before it, and under all that come after.
- Boxes, texts and pictures are taken to the layer of their level. A layer left empty goes.

**A margin that follows a signal pulls an element over its neighbors from some moment on** (version 2.3,
`Host::follow_layout`). One that is described with a margin less than zero floats from the start. What a closure
says is known only once it runs, so the element floats as its margin goes below zero, and is back in the flow as it
does no more. It does not float from the start, as one that `top` shifts does: most such margins are those of the
safe area or of a gap, which cover nothing. They would be painted over what slides over them.

- It floats as one that was described so: in the layer of the others, or in a pane of its own if something inside
  needs a layer.
- It goes back right over what comes before it in the tree (`host/pane_order/before.rs`), and the pane that it had
  only to float is closed. Over all that is in the flow it would cover what slides over it, and with a pane of its
  own a menu in it would be under what is absolute elsewhere.
- Of two that float, the second may go back first. It gets a layer of its own if the other has layers inside, so that
  the other finds its place under it.

The children of an `each` that have a pane each are put in the order of the list when it changes, as
one that came later was painted over the ones after it.

**What is `relative` may be over what is absolute** (version 2.2, `host/floats/relative.rs`), as in
CSS. A background that fills its parent and is absolute hid what came after it, unless that was
absolute as well, and a framework that paints all in the order of the tree, as React Native, could
not be built over that. An element with `relative()` stays in the flow, and floats as soon as one
before it in the same parent may cover it. So it costs nothing where nothing covers:

- An element that is described knows it as it gets its children: it notes the first that floats.
- A node put, changed or taken out by hand asks for a new look at the children of its parent, with
  the next flush, only if it may cover the ones after it, or if one does and it is relative itself.
- What `show` shows is taken as if it was in the place of the `show`, and the rows of an `each` in
  the order of the list.

**A pane has no layer until something is painted in it** (version 2.1, `host/pane_order.rs`). It had
one from the start, only to keep its place. Now it waits over the layer that was on top when it
opened, in a list of the panes that wait there, back to front. When its turn comes, its layer goes
right over that one and the panes after it in the list wait over the new layer. A layer that goes
leaves its list to the one below. A wrapper that only clips or moves what is in it, and a `show`
that shows nothing, have none. Two kinds of pane have a layer anyway: one that scrolls, which is
touched also where it is empty, and one that plays a track, for what is mounted in it on the way to
see it.

## Alternatives Considered

- **The order of the tree for all, with nothing to ask for.** A menu that is absolute goes past the
  row that it is in, and has to cover the rows after it. Apps would have to say how high each thing
  is, as with `zIndex` in React Native.
- **To float all that is relative**, as CSS says it. A tree in which each element asks for it would
  have the area of each compared after each layout.
- **A pane per absolute element.** Tree order among siblings, as React Native, SwiftUI and
  Flutter paint, at the cost of a layer per element.
- **A pane for each absolute element but the first of its parent.** No areas to compare, but a
  drawing made of 500 absolute boxes that do not touch would have 500 layers.
- **Instances of every kind in one store per layer, in tree order.** One draw call per layer for
  any mix of quads, glyphs and images, but a store hands out the lowest free slot: text that grows
  or a row inserted later would take slots out of tree order, and keeping them in order means
  moving instances on insertion.
- **The same for every element, in the flow or not**, as GPUI orders its primitives. It needs the
  bounds of everything on each frame, and what is in the flow does not overlap.
- **A pane of its own, and for good, for each element that a margin it follows pulls.** 1,000 cards pulled at once
  took 14 ms and had 1,003 layers. They take 0.5 ms and have 3.
- **Empty layers that nobody is told of.** The renderers would skip them, and the host would still
  place each one in every frame that scrolls.
- **A depth for each instance and a depth buffer.** Translucent edges still have to be drawn from
  back to front, and the compositor's layers have none.

## Consequences

A pane with absolute content costs one more scene layer and draw call, whatever the number of
absolute elements in it: 100 rows with a badge each are 2 layers, and 100 photos under a caption
each are 3.

A page of 1,000 cards, on a MacBook M4 with `--release`, in µs:

| | Mounted, 1.0 | Mounted, 2.0 | All moved, 1.0 | All moved, 2.0 |
| --- | ---: | ---: | ---: | ---: |
| No float | 935 to 974 | 942 to 1,070 | 65 | 66 |
| A badge each | 955 to 1,028 | 1,007 to 1,064 | 65 | 77 |
| A card under a caption each | 1,807 to 1,941 | 1,939 to 2,312 | 107 | 187 |

The last row was painted wrong before.

6,000 random piles, changed 30 times each, are painted as a walk through the tree says at each of
1,024 points (`tests/paint_order/piles.rs`, which runs 60 of them).

Screens with margins that follow a signal, changed at random, are painted as if they were mounted with those
margins: 2.9 million were compared (`tests/paint_order/pulled.rs`, which compares 1,050).

Absolute elements paint above later siblings in the flow, as in CSS, unless those are relative.
One that goes past the box of its parent is also above what comes after the parent and is relative,
which in CSS would be above it: only the ones before an element in the same parent are looked at.

1,000 cards with words, mounted and then all moved, on a MacBook M4 with `--release`
(`time_a_thousand_cards`, medians of 31):

| | Mounted, ms | Moved, µs | Layers |
| --- | ---: | ---: | ---: |
| Words | 0.95 | 104 | 1 |
| Words and a badge | 1.14 | 162 | 2 |
| Words that are relative, over a cover | 1.26 | 260 | 2 |
| Words that are absolute, over a cover | 1.27 | 262 | 2 |
| Words that a margin they follow pulls | 1.31 | 159 | 2 |

An element that is not relative costs what it did: describing, mounting and dropping a card took
13,065 instructions before and 13,064 with it. What is known of a node that waits went from four
bytes to one.

Content in the flow that goes past the box of its element is under the text of the next one,
as in CSS too.

Content added in the flow after a nested pane opens a new layer below the overlay. After an element
that only fades it does not, unless it has a shadow: what fades stays in its box, which nothing in
the flow overlaps. A page of 1,000 cards with a translucent button each is 1,001 layers, where it
was 2,000, and is mounted in 1.3 ms, where it took 1.8.

Since version 2.1 a row that can be swiped (`components::swipeable`) has one layer at rest, where it
had six, and is mounted in 4.2 µs instead of 4.9. A list of them that scrolls 9 points a frame in a
window of macOS takes 0.45 million instructions a frame instead of 0.58, and one of plain rows 0.20
(300 frames, medians of 3 runs, `--release`).

The area of a float is a rectangle around all that is in it. Two that only touch at an empty corner
are piled, which costs a layer and changes nothing on the screen.

`position: relative` is the default for every element, so `top`, `left`, `right` and `bottom` on an
element in the flow shift it from where the flow put it.

## Prior Art

- [CSS 2, Appendix E](https://drafts.csswg.org/css2/#elaborate-stacking-contexts): the order in
  which what is in the flow and what is positioned are painted.
- [`position`](https://reactnative.dev/docs/layout-props#position) in React Native: all elements are
  relative, so an absolute one goes by its parent.

## References

- [ADR-0002](adr-0002-columnar-scene-with-dirty-pages.md)
- [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md)
- [ADR-0013](adr-0013-mounting-after-the-screen-is-up.md)
- `crates/aratu-ui/src/host/floats.rs`, `crates/aratu-ui/src/host/pane_order.rs`,
  `crates/aratu-ui/src/tests/overlay.rs`, `crates/aratu-ui/src/tests/pane_order.rs`,
  `crates/aratu-ui/src/tests/paint_order.rs`
