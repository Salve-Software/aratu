# ADR-0085: Drawings by the app, painted where they change

**Status:** Accepted
**Date:** 2026-12-24
**Version:** 1.0

---

## Context

A chart, a ring that fills and a signature are shapes that depend on data. An app had boxes, texts,
images and files of SVG, and none of them can draw one.

What paints them was there: `aratu-vector` fills and strokes paths for icons and SVG (ADR-0062), on
the processor. What was not is a way to do it many times a second. A chart that is read with a
finger and a line that is written change in every frame, and only a little.

## Decision

**`canvas(|canvas| …)` is an element that the app draws.** Its function fills and strokes paths on a
`Canvas` with a size, in colors or gradients, and cuts or fades what is drawn inside of a call. A
`Path` is made of points, curves, arcs and circles, or of the text of an SVG. The function runs
again when the size of the element or a signal that it read changes. `measure` tells that size to a
signal, for any element.

**The function makes data, and paints nothing.** It is a list of shapes, which can be compared with
the list before it, and thrown away when the element is not near sight.

**The picture is an image** (ADR-0025) as large as what is drawn, in the pixels of the screen, up to
4,096 on its longer side. All that moves, scales, fades, cuts and shares images holds for it.

**A drawing that changes is painted where it changed.** The second time that one is drawn while it
shows, its picture is kept, until a second goes by without a change. What is painted is the box
around the shapes that differ. For a line that only got longer it is the box around its new end,
since what a line covers does not depend on what follows. A picture that has to be larger grows by
half of itself, so that a line across the screen needs that a few times and not in every frame.

**An image can change in part.** `Images::update` takes the rows of a region, and each backend
writes those and nothing else. A texture that a frame in flight reads is changed by the GPU, from a
buffer. What the processor paints on Android is drawn again under that region only (ADR-0078).

**On Apple systems the picture is in a surface that the compositor may be reading.** So surfaces
take turns: the one before the last, once nothing shows it, gets what it lacks from the one that
shows and then the new rows. There are two spare ones, and a third if the compositor is late to let
go. They are freed when the drawing rests.

## Alternatives Considered

- **What the systems have**, Core Graphics and `android.graphics.Canvas`. Two looks for one drawing,
  a call to Java for each shape, and no way to know what changed. Core Graphics was not faster
  either, as shown below.
- **The GPU**, with triangles or in a compute shader. A small app has no GPU to itself here, on
  purpose: it takes memory and time to start (ADR-0009, ADR-0078).
- **A function that paints in each frame**, as in game engines. A screen at rest would work, and
  what did not change would be painted again.
- **A picture in tiles**, of which only some change. It pays for drawings larger than a screen, with
  an image and a draw call for each tile.
- **Growing in steps of 64 pixels.** 32 new images for a line across 2,000 pixels, where half of the
  size takes 10.

## Consequences

Painting on a MacBook M4, best of 300, ours and Core Graphics into a bitmap of the same size:

| | Ours, ms | Core Graphics, ms |
| --- | ---: | ---: |
| The line of a chart | 0.15 | 0.18 |
| The line with an area in a gradient | 0.35 | 1.73 |
| A line of 365 points | 0.71 | 2.26 |
| A ring | 0.09 | 0.10 |

A line that gets one point longer, at a scale of 2.625, best of 200, in µs:

| Points | The end of it | All of it |
| ---: | ---: | ---: |
| 50 | 33 | 87 |
| 400 | 27 | 247 |
| 2,000 | 125 | 690 to 817 |
| 8,000 | 490 | 2,517 to 2,705 |

- **On Android** the thread that draws took 3.28 ms for each point of ink in `examples/drawing`, and
  now 0.62, of which 0.44 is the emulator's way to unlock a buffer. Its three rings, which fill for
  a second as it opens, are painted into the screen in 0.14 ms a frame, from 2.7 to 3.5 (ADR-0077).
- **On macOS** a frame of `drawing --auto --write` takes 2.4 million cycles of the process, not 3.5.
  Giving the point to the compositor takes 28 µs, where a copy of the picture took 300 to 600.
- **All the points of a line are made and compared again for each new one**, which is what grows in
  the table. An app that takes notes for an hour should give the lines that are done a canvas of
  their own.
- **A drawing that changes takes its memory twice**, in the app and in the image, and up to five
  times on Apple systems, until it rests for a second. The first change after that paints all of it.
- **There is no text on a canvas.** Labels are elements beside it.

## References

- [ADR-0025](adr-0025-images-as-pictures-with-a-texture-each.md),
  [ADR-0062](adr-0062-icons-as-glyphs-and-drawings-from-svg.md),
  [ADR-0078](adr-0078-android-screens-as-surfaces.md),
  [ADR-0084](adr-0084-touches-as-they-come.md)
- `crates/aratu-ui/src/canvas.rs`, `crates/aratu-ui/src/host/sketches.rs`,
  `crates/aratu-vector/src/paint/painted.rs`, `crates/aratu-scene/src/images.rs`,
  `crates/aratu-metal/src/shared_image.rs`
- `examples/drawing`
