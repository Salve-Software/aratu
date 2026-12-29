# ADR-0106: Shadows of the Shape of an Image

**Status:** Accepted
**Date:** 2026-12-25
**Version:** 1.0

---

## Context

`shadow` is that of a box. Under a picture with a clear background, such as a product, a sticker or
an icon, it is a dark box that shows through. What is wanted there is the shadow of what is opaque,
the `drop-shadow` of CSS.

The systems have it as a filter over what is drawn. Core Animation makes the shadow of a layer with
no path from its contents, and Android 12 has effects to blur, tint and offset a copy. Both draw the
image apart and blur it, and do so again whenever what is around it is drawn again. Older versions
of Android have nothing.

## Decision

**The shadow is worked out once, on the thread that decodes the image.** The decoder knows how the
image is in its box, with its corners. What it covers is averaged into texels of up to half a
deviation, and blurred there. The more it is blurred the fewer texels say as much: a deviation of 12
pixels makes 162 x 112 texels of a box of 900 x 600. Both come back in one answer, so no frame shows
the image without its shadow.

**It is shown by a box that is filled with an image**, a new kind of quad. Pictures are painted over
all the boxes of their layer, and a shadow among them would fall on the box of the next element. A
quad has its place in the order: over the box of its element, and under what comes after it. The
style takes no room for it. It is that of a gradient in the table (ADR-0102) with no color of its
own, and the shader of the pictures draws it, so there is no other pipeline to make when an app
starts.

**The quad is there from the first frame, and is clear until the image is decoded.** Otherwise the
shadow of an image that comes late would be over elements that are there already.

**The color is mixed in when it is shown.** What the decoder makes is how dark each texel is. A new
color or place for a shadow paints its few texels again, and decodes nothing.

**Each shadow is of the image alone**, as those of a box are. In CSS a second filter also casts the
shadow of the first one.

## Alternatives Considered

- **The filters of each system.** A pass of its own with a blur whenever the screen is drawn, looks
  that differ between systems, and nothing for the processor and for Vulkan.
- **A picture under that of the image.** The first version. The random tests found that it covered
  boxes that come after it, and that the order depended on when each image was decoded.
- **The atlas of the glyphs**, where images in one color are (ADR-0062). One texture for all, and
  colors that cost nothing. It needs a shader for boxes that sample masks in each backend, and Core
  Animation would still need the color mixed in. A shadow that moves is common, and one whose color
  changes in each frame is not.
- **`shadow` that follows the shape where there is an image.** Nearly all images are opaque and fill
  their box, and theirs would take a texture for what a formula gives.

## Consequences

What it takes to make one, in milliseconds on the decoding thread of an Apple M4, by how much it is
blurred:

| Image         | Deviation of 3 px | 12 px | 30 px |
| ------------- | ----------------: | ----: | ----: |
| 300 x 300     |              0.28 |  0.04 |  0.02 |
| 900 x 600     |              1.66 |  0.21 |  0.11 |
| 1,206 x 2,622 |              2.82 |  1.24 |  0.66 |

Reading what the image covers takes from 0.01 to 0.34 ms more. To paint, it is the cheaper of the
two: sixty that cover 380 points each, one over the other at 3 pixels a point, take 3.1 ms of the GPU
of the same Mac, and as many of `shadow` take 8.1 ms.

- An element without such a shadow pays nothing. An image with one takes the texels of the shadow,
  four bytes each, and one more draw call.
- The edge of the shadow of a full box is within 4 levels in 255 of the formula that `shadow` uses.
- `spread` does not count: it would have to grow the shape.
- A canvas whose drawing changes has the shadow made again on the thread of the app.
- A quad can show an image for other uses, as long as the image is not updated while it shows.
- An image just out of sight is kept while its shadow is in sight.

## Prior Art

- [`drop-shadow()`](https://drafts.csswg.org/filter-effects-1/#funcdef-filter-drop-shadow) in CSS:
  the shadow of what is opaque, and not of the box.

## References

- [ADR-0025](adr-0025-images-as-pictures-with-a-texture-each.md),
  [ADR-0053](adr-0053-shadows-and-gradients-in-the-one-quad.md),
  [ADR-0102](adr-0102-gradients-of-many-colors.md),
  [ADR-0104](adr-0104-many-shadows-and-those-inside.md)
- `crates/aratu-image/src/shade.rs`, `crates/aratu-ui/src/host/pictures/shades.rs`,
  `crates/aratu-scene/src/quad.rs`, `crates/aratu-render/src/shaders/picture.wgsl`
