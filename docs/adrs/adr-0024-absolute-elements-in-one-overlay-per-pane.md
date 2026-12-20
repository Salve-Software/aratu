# ADR-0024: Absolute elements paint in one overlay per pane

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.0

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

## Decision

`absolute()` sets taffy's `position: absolute` and paints the element in its pane's overlay: one
more pane made on the first absolute element and shared by all the others in that pane.

- The overlay takes the offset, clip and opacity of its pane. A badge in a scrolling list moves
  with the list and is cut by it.
- The overlay stays above everything the pane paints in the flow, including panes opened inside
  it later: `top_of` leaves the overlay out when finding where the flow's next layer goes, as it
  already did for the scroll indicator. The indicator stays above the overlay.
- Inside the overlay, absolute elements paint as content in the flow does: their quads, then
  their text, in the order they were added. An `offset`, `opacity` or scroll element inside an
  absolute one opens its pane inside the overlay.
- Every element is `position: relative` in taffy, as in React Native, so an absolute element is
  placed against its parent's padding box rather than against the nearest positioned ancestor.
- The overlay is closed with its pane. Removing the last absolute element leaves it empty.

## Alternatives Considered

- **A pane per absolute element.** Tree order among siblings, as React Native, SwiftUI and
  Flutter paint, at the cost of a layer per element.
- **Instances of every kind in one store per layer, in tree order.** One draw call per layer for
  any mix of quads, glyphs and images, but a store hands out the lowest free slot: text that grows
  or a row inserted later would take slots out of tree order, and keeping them in order means
  moving instances on insertion.
- **Overlap-aware batching**, where an element waits for a later batch only when it covers
  something drawn earlier, as GPUI orders its primitives. It needs every primitive's final bounds
  each frame; the retained scene keeps none of that across frames.

## Consequences

A pane with absolute content costs one more scene layer and draw call, whatever the number of
absolute elements in it: 100 rows with a badge each were 2 layers in the test.

Absolute elements paint above later siblings in the flow, as in CSS, not in tree order as in React
Native. Two absolute elements that overlap each other follow the rule inside any layer: all quads
under all text. Content added in the flow after a nested pane still opens a new layer below the
overlay.

`position: relative` is the default for every element, so `top`, `left`, `right` and `bottom` on an
element in the flow shift it from where the flow put it.

## References

- [ADR-0002](adr-0002-columnar-scene-with-dirty-pages.md)
- [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md)
- [ADR-0013](adr-0013-mounting-after-the-screen-is-up.md)
- `crates/aratu-ui/src/overlay_tests.rs`
