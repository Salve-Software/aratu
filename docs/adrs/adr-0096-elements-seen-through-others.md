# ADR-0096: Elements Seen Through Others

**Status:** Accepted
**Date:** 2026-12-25
**Version:** 1.0

---

## Context

A list that fades out at its ends, a picture in the shape of an icon, words full of color, lines
that glow while they wait for their words: each is something seen as much as another thing is
opaque. UIKit has `layer.mask`, SwiftUI `mask`, Compose a layer with `BlendMode.DstIn`, and React
Native `MaskedView`. We had clips along boxes and round corners (ADR-0092).

No renderer of ours has groups. Each layer of the scene goes straight to the window and fades by
itself, which is what makes a frame cheap. A mask needs all that is seen through it as one picture:
where a red box covers a blue one, half of the red shows over what is behind both, and none of the
blue.

## Decision

**`Element::mask(mask)` shows an element only where another is opaque**, whatever its color, and as
much as it is. `Node::set_mask` does the same by hand. The mask is any element: it has a layout, it
may move, and it may read signals. It is laid out in a column as large as the element, and nothing
of the element is seen past its box. A mask with nothing in it hides all.

**The mask is a child in the tree that only the renderers get to know of.** The first child of the
element holds it, over all of its box. It takes no touches, screen readers and the inspector do not
find it, it is not in what scrolls, and rules of the app (ADR-0095) are not told of it.

**A layer of the scene says which part it has in which mask**: `Masking { within, around }`. A part
is the shape or the content, and a mask goes by one of the layers of its shape. Those of a mask
follow each other in the paint order. So the scene has the layers that it had, what scrolls in a
mask is still a layer that moves, and one without masks is drawn as before.

**The opacity of the element goes to its shape.** So it fades as one, which other elements do not.

**Each backend masks in its own way:**

- **Core Animation** has a node for the content, with `CALayer.mask`, and one for the shape.
- **On the GPU** what is under the largest opaque box of the shape goes straight to the window. Only
  the parts around that box need canvases: the shape is drawn in one and the content in another,
  which the first then cuts. The window gets them as pictures. The canvases have as many pixels as
  those parts, in steps of 64, and are kept while frames use them.
- **The processor** finds the same box and draws the content there and nothing else. Around it, it
  draws the content over what is there, and then brings back as much of that as the shape is clear.
- **The surfaces of Android** show all of a mask in one group, as if it were one layer. A list under
  soft ends is different: the compositor goes on moving it, whole. Over the soft parts goes a
  drawing of what is behind the mask, as much as the shape is clear. The sum is the same, and that
  drawing is made again only when what is behind it changes. This is done for a mask that does not
  fade, has a scroll view in it, and is one opaque box for at least half of its area.

## Alternatives Considered

- **A property for lists, as `fadingEdge` of Android.** It would be the cheapest for that, and none
  of the others could be made with it.
- **The mask in the shader of each box and letter**, as one more thing to multiply by. No canvas is
  needed. But each thing would be cut by itself, and what is under a box would show through it along
  the soft edge.
- **An image as the mask.** It could neither move, nor read signals, nor follow the size of the
  element.
- **To draw what is behind over the content**, as apps do with a gradient in the color of the page.
  It is right as long as what is behind is known and does not change. It is a way to draw a mask,
  as our surfaces do for lists, and not one to describe it.

## Consequences

MacBook M4, `--release`, medians. A list as large as the window of 1179 x 2556 pixels, which moves
in each frame:

| | Plain | With soft ends |
| --- | ---: | ---: |
| On the processor | 0.25 ms | 0.48 ms |
| On Metal, with reading the frame back | 2.42 ms | 2.87 ms |

Android emulator, a list of 5,000 rows that is thrown again and again, shown by surfaces alone:

| | Processor time in a second |
| --- | ---: |
| Plain | 188 ms |
| With soft ends | 190 ms |
| With soft ends, all in one group | 499 ms |

- The two canvases of a mask on the GPU are as large as its soft parts. Those of a shape with no
  opaque box, as words, are as large as what is seen of it.
- On Android what is in other masks is drawn again when something moves in it, until the GPU takes
  over (ADR-0078).
- Native views and materials are not masked. They are views of the system between the layers.
- A text and a field have no mask of their own. They go in a row or a column that has.
- A template with a mask is refused: a copy gets one by `Node::set_mask`.
- An element with a mask has a layer more for its shape and one for itself.

Fourteen cases are compared on every backend, and masks in one another change at random there.
27,500 random stories of nodes, and 2,500 screens that change at random, look as what is described
at once.

## Prior Art

- [CSS Masking](https://drafts.csswg.org/css-masking-1/): an element seen as much as another image
  is opaque.

## References

- [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md),
  [ADR-0060](adr-0060-one-renderer-for-every-gpu.md),
  [ADR-0077](adr-0077-a-scene-drawn-by-the-processor.md),
  [ADR-0078](adr-0078-android-screens-as-surfaces.md),
  [ADR-0092](adr-0092-clips-with-round-corners.md)
- `crates/aratu-scene/src/mask.rs`, `crates/aratu-render/src/renderer/masks.rs`,
  `crates/aratu-raster/src/masked.rs`, `crates/aratu-metal/src/layers/stack.rs`,
  `crates/aratu-surfaces/src/arrangement/masked.rs`, `crates/aratu-ui/src/host/masks.rs`,
  `crates/aratu-render/src/conformance/masks.rs`, `examples/masks`
