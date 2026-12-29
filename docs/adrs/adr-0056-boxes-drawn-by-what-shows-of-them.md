# ADR-0056: Boxes drawn by what shows of them

**Status:** Accepted
**Date:** 2026-12-22
**Version:** 1.1

---

## Context

One shader drew every box: fills, borders, gradients and shadows (ADR-0053), as an instance of four
corners for each slot. On the Android emulator, whose GPU is SwiftShader on the CPU, a frame of the
suite's screens took 28.9 ms for text, 37.6 for a list and 178 for 128 boxes one inside another. The
native arms took a frame there. An M4 took 0.29, 0.37 and 1.50 ms for the same.

Three things cost what does not show:

- SwiftShader sets up each instance as a draw of its own, and runs both sides of every branch.
- A fragment works out a border, a gradient and a blur also where there is only a fill.
- Whatever a later box hides is painted first. The nested boxes paint the screen 17.7 times over.

## Decision

**Slots are drawn as triangles.** The shader takes the slot from the number of the vertex and reads
both columns itself. An index buffer for 4,096 quads, 48 KB, serves every draw.

**Each box goes to the simplest shader that draws it** (`Looks`, in `aratu-render`): one for fills
with corners all alike, one for borders, gradients and corners that differ, and one for everything.
A change of shader costs as much as some 16,000 pixels, so a small box takes the shader of its
neighbours: for each page of 64 slots, the cheapest way through is found in one pass over it. Pages
with nothing in sight are left out.

**A frame starts after the last box that hides everything** before it, cleared to the color of that
box. A backend skips the layers and the slots under it.

**A box is drawn without the part another one hides.** For large boxes of a page, `Looks` finds how
many slots ahead the ones are that hide the most of them: 1 for a shadow under its box, 2 for nested
boxes with a line on one side. Runs that gain more than a change of shader costs are drawn as four
quads a slot, above, below, left and right of what is hidden. The vertex shader reads both boxes and
works out the hole itself: the later one's rectangle, without the ends its round corners are at, a
little over half a pixel in, and nothing if that box lets anything through. So a wrong guess of
`Looks` costs time and never shows. Layers that are faded or turned are drawn whole.

All of it is shared by the Vulkan and the wgpu backends, and by Metal since version 1.1 (ADR-0060).
The five pipelines of boxes, that of pictures and that of glyphs are made in one call, with what the
driver compiled for one used in the next.

## Alternatives Considered

- **Opaque boxes first, front to back, with a depth buffer.** The textbook answer, and slower
  everywhere: the nested boxes went from 179.8 to 199.8 ms on SwiftShader and from 1.53 to 2.53 on
  the M4, tiles from 33.2 to 41.1 and from 0.34 to 0.45. Two passes over the slots, depth writes and
  an attachment to clear cost more than the few pixels saved on most screens.
- **Another shader whenever the look differs.** 3,000 tiny boxes of two kinds in turns took 32.9 ms
  against 2.8 when joined (SwiftShader), and 1.55 against 0.3 (M4).
- **Six vertices a slot and no index buffer.** The M4 took 0.35 to 0.37 ms for text instead of 0.29.
- **A fourth shader with no blending for boxes with nothing to blend.** 1.3 against 1.95 ms for a
  full screen on SwiftShader. Not worth a pipeline once hidden boxes are gone; to be weighed with a
  phone.
- **The hole found by the shader alone**, looking at a few slots ahead. It would do so for every box,
  where the page's best distance, found once when the page changes, is a number of the draw.
- **Holes past the page and past the layer.** Past the page nothing is known when a page is looked
  at, so a run that got there goes on; what is hidden by another layer is drawn, but for whole
  screens.

## Consequences

Time of the GPU for a frame, 1080 by 2424, ms, medians of 40 (SwiftShader) and 200 frames (M4), of
the first build and of this one:

| Screen, size M | SwiftShader | | M4, KosmicKrisp | |
| --- | ---: | ---: | ---: | ---: |
| text-flow | 28.9 | 2.0 | 0.29 | 0.19 |
| list-scroll | 37.6 | 3.6 | 0.37 | 0.30 |
| styled-cards | 35.4 | 3.8 | 0.40 | 0.29 |
| grid-dashboard | 30.3 | 3.6 | 0.38 | 0.30 |
| flex-wrap-tiles | 33.8 | 2.7 | 0.34 | 0.24 |
| nested-chain | 70 | 1.9 | 0.73 | 0.27 |
| nested-chain, size L | 178 | 3.1 | 1.50 | 0.31 |
| tree-fanout | 48.8 | 6.5 | 0.58 | 0.45 |
| tree-fanout, size L | 74.9 | 8.7 | 0.75 | 0.55 |

Of the nested boxes, size L, triangles alone gave 163 to 172 ms on SwiftShader, the shader for each
box some 32, the frame that starts later 30, and leaving out what is hidden 3.

In the suite, on the emulator, size L of the nested boxes went from 35.3 to 16.9 ms from the change
to the screen, which is one frame and what Views take.

What it costs:

- Vulkan 1.1, or `VK_KHR_storage_buffer_storage_class`: the vertex stage reads storage buffers.
  Without them wgpu's OpenGL fallback does not draw.
- Seven pipelines instead of three. The emulator takes 17 ms to make them, on a thread that is ahead
  of the window. On SwiftShader itself sharing what was compiled took it from 110 to 18 ms.
- 48 bytes a page in `Looks`, and a microsecond or so for each page that changes, more when it has
  large boxes. On Android that is on the thread that draws (ADR-0057).
- Gradients over the whole screen cost 1.06 instead of 0.78 ms for eight of them on the M4.
- The edge of a round corner may differ by up to 4 of 255 on SwiftShader when its box is drawn in
  pieces, for it places corners to a sixteenth of a pixel. On the M4 and lavapipe, by 2 at most.

`boxes_that_hide_others_look_as_if_each_was_drawn_whole`, a case for every backend, draws boxes of
every kind over one another in one layer, and with a layer for each, where none is cut.

## Prior Art

- [The whole web at maximum FPS](https://hacks.mozilla.org/2017/10/the-whole-web-at-maximum-fps-how-webrender-gets-rid-of-jank/),
  by Lin Clark: opaque shapes from front to back, so that the pixels behind them are skipped, as
  WebRender draws a page. It is the first of the alternatives above.

## References

- [ADR-0039](adr-0039-vulkan-by-hand-on-android.md),
  [ADR-0053](adr-0053-shadows-and-gradients-in-the-one-quad.md),
  [ADR-0057](adr-0057-the-drawing-thread-is-told-by-messages.md),
  [ADR-0060](adr-0060-one-renderer-for-every-gpu.md)
- `crates/aratu-render/src/looks.rs`, `crates/aratu-render/src/shaders/quad.wgsl`,
  `crates/aratu-vulkan/src/pipelines.rs`
