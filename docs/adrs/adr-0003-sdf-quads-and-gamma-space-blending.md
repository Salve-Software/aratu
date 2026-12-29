# ADR-0003: SDF Quads, One Draw Call per Layer, Gamma-Space Blending

**Status:** Accepted
**Date:** 2026-12-19
**Version:** 1.1

---

## Context

**Problem:**
Almost everything on an app screen is a rectangle: background, card, button, border, divider.
Drawing each one with its own geometry, a texture or a GPU state change multiplies draw calls, and
the draw call is what costs the most on the CPU.

**Requirements:**

- A whole layer in a single draw call
- Rounded corners, border and antialiasing with no texture and no MSAA
- Color equal to the one the designer sees in the rest of the system

---

## Decision

- **Four-vertex instance.** Each quad is one instance of a triangle strip; the vertex shader
  positions it from the instance's rect.
- **SDF in the fragment shader.** The signed distance to a rounded box gives the shape, the border
  and one device pixel of antialiasing. The quad grows by one pixel to fit the fringe.
- **One draw call per layer**, with premultiplied alpha and no depth buffer.
- **Gamma-space blending.** The render target is a format without the sRGB suffix (`Bgra8Unorm` in
  the window, `Rgba8Unorm` offscreen), and sRGB colors pass through with no conversion.

It is the technique of GPUI, from the Zed editor, adapted to persistent buffers (ADR-0002).

---

## Alternatives Considered

- **Tessellating the corners.** More vertices per quad and antialiasing that depends on MSAA, which
  costs memory and bandwidth on a phone GPU.
- **Nine-slice texture.** One texture per combination of radius and border, and a texture switch
  breaks the batch.
- **Linear blending, with an sRGB target.** It is the physically correct one, but UIKit, Android and
  browsers blend in gamma space. A translucent color over white would come out different from the
  same value in a native app, and text would come out thinner. Passed over for fidelity to the
  system, not for cost.

---

## Consequences

**Positive:**

- 100,000 quads in 1 draw call; the whole example screen in 2
- No texture and no extra shader per shape variation

**Negative:**

- **A single radius per quad.** Corners may be left square, and since version 1.1 a quad may be a
  gradient or a shadow, in the same 16 bytes (ADR-0053).
- **Translucent over translucent is not physically correct**, as on the platforms. Accepted.
- **With no depth buffer, paint order is the order of the instances** (ADR-0002).
- **Every fragment pays for the SDF**, including the interior of a large rectangle: a length and a
  clamp for a box with no border (ADR-0053). If the profile shows that the GPU is the bottleneck,
  the interior can become an opaque quad with no SDF.

---

## Prior Art

- [Leveraging Rust and the GPU to render user interfaces at 120
  FPS](https://zed.dev/blog/videogame), by Zed: rectangles with round corners from a signed
  distance, in one instanced draw. It is the technique used here.
- [2D distance functions](https://iquilezles.org/articles/distfunctions2d/), by Inigo Quilez: the
  exact distance to a box with a radius for each corner.

---

## References

- `crates/aratu-render/src/shaders/`, `crates/aratu-metal/src/quad.metal`
- ADR-0002, ADR-0053
