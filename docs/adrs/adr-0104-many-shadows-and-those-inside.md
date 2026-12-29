# ADR-0104: Many Shadows, and Those Inside

**Status:** Accepted
**Date:** 2026-12-25
**Version:** 1.0

---

## Context

An element had one shadow, outside of its box (ADR-0053). Design tools and CSS give it a list: one
short and dark with one long and pale is the usual look of a card, and one inside of the box is that
of a field, of a pressed button and of the edge of a photo. An app had to put an element inside of
another for each, and there was no way to have one inside.

## Decision

**`shadow` and `inner_shadow` add.** The first one goes over the others, as in CSS. Each is a quad
of its own: those outside are painted under the box, and those inside over it and under its content.

**A shadow inside is what is around a hole, blurred.** The hole is the inside of the border, moved
by the offset and smaller by the spread. Its light is worked out as a shadow outside is, and the
shadow is what is left. The style of the quad keeps where the hole is in the color that a shadow
does not use: 11 bits for each side of the offset and 10 for the spread, in eighths of a point. The
offset ends at 127 points, and the spread at 63. So the style is still 16 bytes, all are in the one
draw call of the layer, and there is no new pipeline.

**On layers of Core Animation, a layer that is cut along the box has another in it**, which casts
the shadow of a path with a hole. That one is as many layers as a border with uneven corners takes.

**An element has room for one shadow, and asks for memory for more.** Most of those that have any
have one.

## Alternatives Considered

- **`is_inset` as a field of `Shadow`**, as in CSS. Every `Shadow` written so far would have to tell
  it, and one list for both hides that they are painted in different places.
- **A border and a blur for the inside.** A blur needs a texture and two passes, for each size.
- **A kind of its own among the four of a style.** The fourth is that of the gradients of many
  colors. What tells the two shadows apart is a color that was always zero.
- **A list for the shadows of each element.** Mounting a card with one took 5.8% more instructions.

## Consequences

60 boxes of 260 x 260 points over each other, with 40 points of blur, 3 pixels a point, Metal on a
MacBook M4, `--release`, the best of 72 frames, before and now:

| | Before | Now |
| --- | ---: | ---: |
| A shadow | 8.48 ms | 8.48 ms |
| A shadow, round at the top only | 9.19 ms | 9.15 ms |
| A shadow inside | | 5.38 ms |

- A shadow inside paints fewer pixels than one outside: none past its box.
- The other kinds took as long as before within 0.1 ms, but for a box with a border, at 60 of 390 x
  860 points: 6.80 ms and not 6.59.
- To mount a card of four boxes takes 15,564 instructions and not 15,423, and to change a color 442
  as before.
- On the processor, rows of a box share their memory now: to paint a card with a shadow takes 7.50
  million instructions and not 7.89.
- `Element::shadow` took the place of the one before it, and now adds to it.
- An offset past 127 points or a spread past 63 is cut there. A shadow outside has no such limit.
- At the corners the light is that of four rows of the hole, within 8 levels in 255 of the whole
  integral.

## Prior Art

- [`box-shadow`](https://drafts.csswg.org/css-backgrounds-3/#box-shadow) in CSS: a list of shadows
  with the first on top, a spread, and `inset`.

## References

- [ADR-0053](adr-0053-shadows-and-gradients-in-the-one-quad.md),
  [ADR-0101](adr-0101-a-radius-for-each-corner.md),
  [ADR-0102](adr-0102-gradients-of-many-colors.md)
- `crates/aratu-scene/src/quad.rs`, `crates/aratu-render/src/shaders/quad.wgsl`,
  `crates/aratu-metal/src/boxes/inner_shadow.rs`, `crates/aratu-raster/src/boxes/hole.rs`,
  `crates/aratu-ui/src/host/shadows.rs`, `crates/aratu-render/src/conformance/inner_shadows.rs`
