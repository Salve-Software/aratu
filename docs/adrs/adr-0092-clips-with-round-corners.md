# ADR-0092: Clips With Round Corners

**Status:** Accepted
**Date:** 2026-12-24
**Version:** 1.0

---

## Context

A card with round corners has a picture along its top, or a band of color. The corners of the
picture have to be those of the card. `clip()` cut along the box of the element, so the app had to
round the top corners of the picture by hand, less the border, and nothing helped with a list, a map
or a row that slides under a finger.

`UIView` cuts along the corners with `clipsToBounds`, and Android along an outline.

## Decision

**`clip()` cuts inside of the border, along the corners that `radius` and `corners` round.** So does
what scrolls. Touches are cut the same way. There is no other name for it: an element with round
corners whose content sticks out of them is what nobody asks for.

**A clip is a box and an arc for each corner**, in 32 bytes. The clip of an element inside of
another is what is in both. Where a card is cut by the edge of a list, its corner goes on out of
sight: the arc keeps how far past the box it starts, in 255ths of its radius, and what is left of
the corner is cut where it was. Of two arcs in one corner the one that cuts more stays.

**Each backend cuts in its own way.**

- **The processor** draws the layer over the corners, and puts back what was there, by how much of
  each pixel is out of the arc. Nothing that draws has to know of it.
- **The surfaces of Android** move with the compositor, which cuts along boxes only. A layer with
  round corners stays in the surface of the window while its content scrolls: strips of it are drawn
  again, and the pixels of its corners.
- **On the GPU** there are four shaders more, for boxes, pictures, letters and holes, with the arcs
  as constants. Only layers with a round clip use them.
- **Core Animation** gets a layer inside of the one that cuts along the box, with the corners of the
  whole box of the card, also out of sight, which move along the track of the content. Corners of
  two boxes take two such layers. Hosted views go in them as well.

## Alternatives Considered

- **The corners given to the content that reaches them**, as an app does by hand. Core Animation
  does not get faster: 120 cards take 7.1 ms with corners of their own and 6.8 with a mask. It does
  not work for what crosses a corner, nor for a list that scrolls.
- **A path as a clip.** It would take any shape, as a path has to be filled for each frame that
  moves it, on the processor of each platform.
- **The corner of the box in sight, when a card leaves it.** The arc would run along the edge of the
  list with the card, which is seen.
- **A picture of the layer cut once**, as a texture. It is drawn again whenever its content changes,
  and takes the memory of the card at the size of the screen.

## Consequences

MacBook M4, `--release`, medians:

| | Along the box | Along the corners |
| --- | ---: | ---: |
| 6 cards with a band, on the processor, 1179 x 2556 | 0.41 ms | 0.44 ms |
| 6 cards with a picture | 2.57 ms | 2.60 ms |
| 8 cards on Metal, with reading the frame back | 1.38 ms | 1.47 ms |
| 3 large cards on Core Animation, with reading it back | 5.18 ms | 5.30 ms |
| 120 small ones | 7.16 ms | 6.78 ms |

- The renderer of the GPU makes 12 pipelines and not 8, which takes 0.09 ms more on Metal. Other
  layers are drawn as before: 1,000 of them take 0.35 ms.
- On the GPU a pixel at the edge of a corner has a little less of what is behind the card where
  several things are drawn over each other there, for each of them is cut by itself. On the
  processor it does not.
- A turned layer is cut along the box around it, with no corners, as before.
- A round list on Android draws the strips and the corners of each frame, which a square one leaves
  to the compositor.
- Shadows and the box of the card itself are not cut: they are of the element and not in it.

## Prior Art

- [Corner clipping](https://drafts.csswg.org/css-backgrounds-3/#corner-clipping) in CSS: what a box
  cuts, it cuts along its round corners.

## References

- [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md),
  [ADR-0060](adr-0060-one-renderer-for-every-gpu.md),
  [ADR-0077](adr-0077-a-scene-drawn-by-the-processor.md),
  [ADR-0078](adr-0078-android-screens-as-surfaces.md)
- `crates/aratu-scene/src/clip.rs`, `crates/aratu-raster/src/corners.rs`,
  `crates/aratu-render/src/shaders/layer.wgsl`, `crates/aratu-metal/src/layers/corners.rs`,
  `crates/aratu-surfaces/src/space.rs`, `crates/aratu-render/src/conformance/clips.rs`
