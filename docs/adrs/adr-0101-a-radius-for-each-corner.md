# ADR-0101: A Radius for Each Corner

**Status:** Accepted
**Date:** 2026-12-25
**Version:** 1.0

---

## Context

A box had one radius and the set of corners that it rounds (ADR-0053). That is not enough for a
sheet of iOS 26, with 38 points at the top and 54 at the bottom, nor for the bubble of a chat, which
has one small corner. CSS, React Native, `GradientDrawable` and `UICornerConfiguration` take a
radius for each corner.

A style is read by the shaders for each box of each frame. It has 16 bytes, two colors among them,
and more would be paid by every box for the sake of a few.

## Decision

**The four radii are in the 16 bytes there were.** A corner has 11 bits, and the four share 2 more
that say how long a step is: 1/32 of a point for radii of up to 64 points, 1/8 up to 256, 1/2 up to
1,023 and 2 up to 4,092. The bits come from the radius, the corners and what the kind of a box did
not use. A picture gave 16 of those of its image, so that a scene has room for 65,536 images at
once. `Radii` in `aratu-scene` hides all of it.

**`radius` and `corners` mean what they did, and `corner_radius(corners, radius)` comes after
them.** A corner that `corners` left square stays so whatever radius the box gets later, also by
hand, until it is named.

**Radii fit as in CSS.** Where two do not fit on a side, all of them get smaller by the same part.
So one arc may be as long as a side, and a square with one corner of its size is a quarter of a
circle. Before, no radius went past half of the shorter side.

**A pixel looks at the nearest corner only.** The radii go from a vertex to its pixels as two words
of half floats. Where an arc goes past the middle of a side, more than one corner may cut a pixel:
`BoxPlan` sends those boxes to the shader that draws everything, which looks at the four. A layer
that gets smaller along a track may make an arc long on its way, so its uneven boxes go there too.

**Core Animation does what it can by itself.** `cornerRadius` and `maskedCorners` make corners that
share a radius. For the others a box is two `CAShapeLayer`s, the fill and the line, and a gradient
or a picture gets a mask. The glass of the system has a radius for each corner of its own. Any other
native view is cut by windows inside of each other, as those of ADR-0092: under a mask the system
would not blur what is behind.

## Alternatives Considered

- **A second radius for some corners.** It covers the sheet and the bubble, takes fewer bits, and
  leaves a limit to explain. With all four, nobody has to know how a style is kept.
- **A larger style.** 4 bytes more are 12% more of what is sent for each box.
- **A box that is cut by a clip**, which already had a radius for each corner (ADR-0092). It takes a
  layer for each box, and has no line along its corners.
- **All four radii at each pixel.** It is the simplest shader, and it was measured: a box with a
  line or a gradient took 12% longer. A test for long arcs in that shader took 6%.
- **Four quads for each box**, so that each has one radius. It takes no work at the pixels, and one
  more kind of run in `BoxPlan`. What was chosen takes nothing that can be measured either.

## Consequences

60 boxes of 390 x 860 points over each other, 3 pixels a point, Metal on a MacBook M4, `--release`,
the best of 144 frames of each, taken in turns. An empty frame that is read back, as these are,
takes 1.1 ms:

| | Before | Now |
| --- | ---: | ---: |
| A fill | 4.32 ms | 4.32 ms |
| With a line | 6.72 ms | 6.61 ms |
| A gradient | 6.60 ms | 6.51 ms |
| Pictures | 6.82 ms | 6.96 ms |
| Shadows of 260 x 260 points | 9.01 ms | 8.41 ms |
| A line, round only at the top | 6.65 ms | 6.57 ms |

- To mount a card of four boxes takes 15,332 instructions and not 15,297, and to change a color 441
  and not 447.
- Painted by the processor, a card with a shadow takes 7.8 million instructions and not 15.0. That
  is not from the radii: to keep them from making shadows slower, each row of a shadow is now worked
  out once and not at each pixel.
- An outline of Core Animation is antialiased in 16 levels, and a mask is one more pass over the
  box. Both are only for corners that `cornerRadius` does not make.
- A radius of more than 64 points that changes a little in each frame moves in steps of 1/8 of a
  point, which move its arc by 1/20.

## Prior Art

- [Overlapping curves](https://drafts.csswg.org/css-backgrounds-3/#corner-overlap) in CSS: radii
  that do not fit are all made smaller by the same part.

## References

- [ADR-0053](adr-0053-shadows-and-gradients-in-the-one-quad.md),
  [ADR-0092](adr-0092-clips-with-round-corners.md)
- `crates/aratu-scene/src/radii.rs`, `crates/aratu-render/src/shaders/shapes.wgsl`,
  `crates/aratu-metal/src/rounding.rs`
