# ADR-0028: Scale and rotation are a transform of the element's layers

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.0

---

## Context

`offset` and `opacity` open a pane for their element, and moving or fading it writes one layer
uniform: no instance is uploaded again (ADR-0012). Press feedback, zoom transitions, spinners
and card flips also need the element to grow and turn without laying anything out, at the same
cost.

## Decision

A scene layer carries a `Transform`: a 2x2 matrix and a translation applied after its offset, in
window points. `.scale(by)` and `.rotation(radians)` open the element's pane as `offset` does and
set that transform, about the center of the element's frame.

- The layer uniform grows from 32 to 48 bytes with the matrix and the translation. Metal and wgpu
  apply them in the vertex shaders after the offset, so changing a transform is one uniform write
  (conformance case `a_transform_is_one_uniform_write`).
- The uniform's `pixel`, used for the one-pixel antialiased edge, is measured in the layer's own
  units: one device pixel divided by the transform's scale. Edges stay one device pixel wide when
  a layer grows or shrinks; for a scale that differs across axes it is their geometric mean.
- Core Animation gets the transform on the layer's container as a `CGAffineTransform`. A layer that
  is not turned moves by its container's position; a turned one keeps the position at the origin
  and moves by the transform's translation, so either way a moving layer sets one property.
- Panes compose: a pane inside a turned element turns with it. A scroll element inside cuts to
  the upright box around where it shows, since clips stay scissor rectangles.
- Taps, the caret of a text field, drags and the accessibility tree map through the transform. A
  finger on a scroll element inside a grown element scrolls it by the distance the finger covers
  in its content, half of it at scale 2.
- The offset, opacity, scale and rotation of one element are followed by one effect: animations
  usually change several of them together.

## Alternatives Considered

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
Core Animation one container. Text and images keep the pixels of their laid out size, so a grown
label is resampled, as with a layer transform in Core Animation.

The adaptive backend counts a moved, faded or turned layer as a change, since it costs the
compositor a commit: hundreds of animated elements move the scene to Metal.

## References

- [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md)
- [ADR-0021](adr-0021-spring-motion.md)
- `crates/aratu-scene/src/transform.rs`
- `crates/aratu-ui/src/transform_tests.rs`
- `crates/aratu-render/src/conformance.rs`
