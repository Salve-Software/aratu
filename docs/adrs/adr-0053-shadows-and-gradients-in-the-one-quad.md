# ADR-0053: Shadows and gradients in the one quad

**Status:** Accepted
**Date:** 2026-12-22
**Version:** 1.0

---

## Context

A quad had a fill, a border and one radius (ADR-0003). Cards, buttons and sheets on both phones
have more: a shadow, a gradient, corners round on one side only, a line under them. Whatever a quad
holds for that is paid by all of them, 100,000 in a layer: in memory, in what a change sends to the
GPU, and in what each pixel reads.

## Decision

**A quad's style is still 16 bytes.** Its kind says what the second color is: a border, the far end
of a gradient, or nothing in a shadow. One half-word is the width of the border, the blur of the
shadow, in 64ths of a point, or the angle of the gradient, in 65,536ths of a turn; another is the
radius, and four bits say which corners it leaves square. What needs two of these takes two quads:
the border of an element with a gradient, and each line of one with a border on some sides only.

**One draw call per layer, in the order of the slots.** A shadow is a quad mounted before the
element's own. The three kinds go in the layer's one instanced draw.

**A shadow is worked out, not blurred.** It is the integral of a normal distribution over the box,
its deviation half of the blur, as in CSS. Away from the corners it is the product of two integrals
along the axes; at the corners, four rows of the box stand for it.

**The pixels of a plain box pay for nothing else.** The four vertices work out what depends on the
quad alone. The fragment shader has one branch, on the sign of a value a plain box needs anyway:
before it only what a fill with corners all alike takes, a length and a clamp. A radius is at least
half a pixel, so that square and round corners are one path.

**On the compositor's layers the system draws them**, as a `CAGradientLayer` and as a layer's shadow
path (ADR-0009). wgpu and Vulkan share the text of their shaders, in `aratu-render`, after a prelude
of their own; Metal has its own. The conformance suite runs the same scenes on all of them.

**Elements that use none hold a null pointer for them.** `.shadow`, `.gradient` and `.border_edges`
keep what they need in a box of the element and in a map of the host, out of the columns every node
has a place in (ADR-0010). A tap goes through a shadow.

## Alternatives Considered

- **A pipeline for each kind.** The kinds alternate in a list of cards, a shadow and a box each, and
  paint order is the order of the slots: a draw call each time, or a layer painted out of order.
- **A blurred texture for each shadow**, kept by size, radius and blur, or cut in nine. Memory for
  each size there is, a pass to make it, and a new one at each frame of an animated size.
- **The first version: all kinds through one path.** It worked out the border, the gradient and the
  corners of every pixel. Plain quads took 25.84 ms a frame against 18.55 before it.
- **Constants of a quad as flat varyings.** On the M4 a flat varying costs more than one
  interpolated without perspective; what counts is how many a pixel reads. Metal's constants are
  interpolated.
- **A quad of 32 bytes** with room for everything. Twice the upload of a change of style, for all.

## Consequences

Milliseconds of GPU for a frame of 2,880 × 1,800, median of 40, interleaved, on a MacBook M4 with
macOS 26.6.2, 22 Dec 2026. Boxes are 8,000 of 200 × 80 points, one over another; small ones
200,000 of 6 × 6.

| Scene | Before | First version | Adopted |
|---|---|---|---|
| Plain boxes | 18.55 | 25.84 | 12.94 |
| Rounded boxes | 18.55 | 25.83 | 12.93 |
| Boxes with a border | 25.08 | 25.83 | 19.19 |
| Small boxes | 4.09 | 4.66 | 3.86 |
| Gradients | – | 25.82 | 12.94 |
| Shadows of 12 points of blur | – | 86.64 | 38.90 |
| 100,000 glyphs | 2.93 | 2.92 | 2.76 |
| 2,000 images of 200 × 200 | 9.06 | 12.21 | 7.10 |
| The same, rounded | 12.84 | 16.01 | 9.86 |

A shadow's pixel costs three times a plain one's, whatever the blur.

The four rows at a corner are at most 2.4 % of full darkness away from the exact integral over
boxes of 60 to 800 points, with radii of up to 30 and deviations from 6 to 40.

An element with a gradient and a border, or with borders on some sides, takes two to five quads.

An element that is mounted later may take a slot that was freed under one mounted before it. If the
two overlap, its shadow may go under the other; a list of cards, whose shadows fall on a
background, is not affected.

## Prior Art

- [Fast Rounded Rectangle Shadows](https://madebyevan.com/shaders/fast-rounded-rectangle-shadows/),
  by Evan Wallace: the shadow of a box as an integral, solved along one axis and sampled along the
  other.
- [`box-shadow`](https://drafts.csswg.org/css-backgrounds-3/#shadow-blur) of CSS: a blur that is
  twice the deviation.

## References

- [ADR-0003](adr-0003-sdf-quads-and-gamma-space-blending.md),
  [ADR-0009](adr-0009-presenting-through-compositor-layers.md),
  [ADR-0010](adr-0010-placing-only-what-layout-changed.md)
- `crates/aratu-scene/src/quad.rs`, `crates/aratu-render/src/shaders/`,
  `crates/aratu-render/src/conformance.rs`, `crates/aratu-metal/src/boxes.rs`,
  `crates/aratu-ui/src/host/trim.rs`
