# ADR-0028: Scale and rotation are a transform of the element's layers

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.2

---

## Context

`offset` and `opacity` open a pane for their element, and moving or fading it writes one layer
uniform: no instance is uploaded again (ADR-0012). Press feedback, zoom transitions, spinners
and card flips also need the element to grow and turn without laying anything out, at the same
cost.

## Decision

A scene layer carries a `Transform`: a 2x2 matrix and a translation applied after its offset, in
window points. `.scale(by)` and `.rotation(radians)` open the element's pane as `offset` does and
set that transform, about the center of the element's frame. `.scale_axes([across, down])` has a
factor for each axis, for a bar that fills from nothing. One below zero mirrors the element.

- The layer uniform grows from 32 to 48 bytes with the matrix and the translation. Metal and wgpu
  apply them in the vertex shaders after the offset, so changing a transform is one uniform write
  (conformance case `a_transform_is_one_uniform_write`).
- The uniform's `pixel`, used for the one-pixel antialiased edge, is measured in the layer's own
  units: one device pixel divided by the smaller of the two scales. `even` has by how much more than
  that each axis grows. The sides of a box are multiplied by it before its edges are worked out, and
  what comes out is divided by it, so an edge is one device pixel wide on every side.
- **Corners, lines and blurs grow by the smaller of the two scales.** A box scaled by 3 across and 1
  down keeps its radius, its border and its shadow. So a box never paints past where its scales take
  its bounds, and what is opaque in it stays so. Nothing else that counts on either has to know of
  the two scales.
- Text is drawn again for the larger of the two, once it is still (ADR-0045).
- Core Animation gets the transform on the layer's container as a `CGAffineTransform`. A layer that
  is not turned moves by its container's position; a turned one keeps the position at the origin
  and moves by the transform's translation, so either way a moving layer sets one property.
- The edges of a turned box are smooth on Core Animation too since version 1.2. UIKit leaves them as
  steps, so the boxes of a layer that has turned allow `allowsEdgeAntialiasing`. Those of a picture are
  sharp on every backend, as two pictures side by side would have a line between them (ADR-0140).
- Panes compose: a pane inside a turned element turns with it. A scroll element inside cuts to
  the upright box around where it shows, since clips stay scissor rectangles.
- Taps, the caret of a text field, drags and the accessibility tree map through the transform. A
  finger on a scroll element inside a grown element scrolls it by the distance the finger covers
  in its content, half of it at scale 2.
- The offset, opacity, scale and rotation of one element are followed by one effect: animations
  usually change several of them together.

## Alternatives Considered

- **Round corners that become ellipses, and lines of two widths**, as Core Animation has them, since
  it scales what it drew. In a shader an ellipse takes the gradient of its distance for each pixel,
  or one more pipeline to compile before the first frame. What an app scales by axis is mostly a
  bar, or something on its way for a fraction of a second.
- **The geometric mean of both scales** for corners, lines and blurs. The area that a corner leaves
  out is that of the ellipse, but a shadow went past the bounds of its box: 6 pixels where they had
  room for 3, in a box four times as wide.
- **A transform per instance.** No layer per element, but every quad and glyph of the element
  would be written again on each change, and its children with it.
- **Transform groups inside a layer**, each instance naming a group whose transform sits in a
  storage buffer. Many turned elements would share one layer and one draw call, at the cost of
  a group index in every instance and hit testing per group. Kept for when hundreds of elements
  animate at once in real screens; the layer per element costs one draw call each.
- **`CATransform3D` on the Core Animation path.** Measured: the same cost as the affine
  transform per property set and per commit.

## Consequences

Measured with every one of 180 or 1,800 tiles turning and pulsing each frame
([benchmark](../benchmarks/2026-12-20-macos-spin.md)). At 1,800 Aratu's main thread works less
than AppKit's (p50 1,142 against 2,098 µs, p99 3,098 against 3,235 µs) and WindowServer spends
less; the process spends more CPU in total (1.46 against 1.38 s) and much more memory on Metal
(123 against 20 MB). At 180, on Core Animation layers, AppKit wins: 0.42 against 0.62 s of CPU.

Each turned element is a scene layer: on Metal one draw call per kind of primitive in it, on
Core Animation one container.

A row of 1,000 that is scaled by hand in each frame takes 193 instructions to set and 501 in the
frame. With one scale for both axes it was 191 and 520: what is not turned asks for no sine since
(medians of 200 frames, `release`, 2026-12-25). A layer has 112 bytes of constants instead of 96.

On iOS and macOS a box with a radius or a border does not look the same on Core Animation layers and
on Metal while its two scales differ. A text that gets four times as wide and no taller takes 16
times the room in the atlas, where four would do.

The adaptive backend counts a moved, faded or turned layer as a change, since it costs the
compositor a commit: hundreds of animated elements move the scene to Metal.

## References

- [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md)
- [ADR-0021](adr-0021-spring-motion.md)
- `crates/aratu-scene/src/transform.rs`
- `crates/aratu-ui/src/tests/transform.rs`
- `crates/aratu-render/src/conformance/layers.rs`
