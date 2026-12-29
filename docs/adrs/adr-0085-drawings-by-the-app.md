# ADR-0085: Drawings by the app, painted where they change

**Status:** Accepted
**Date:** 2026-12-24
**Version:** 1.3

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
around what differs, or several boxes if that is far apart (versions 1.1 and 1.2). For a line that
only got longer it is the box around its new end, since what a line covers does not depend on what
follows. One that begins elsewhere too, as an arc that turns while something loads, has two: one
around each end (version 1.3). A picture that has to be larger grows by half of itself, so that a
line across the screen needs that a few times and not in every frame.

**An image can change in part.** `Images::update` takes the rows of a region, and each backend
writes those and nothing else. A texture that a frame in flight reads is changed by the GPU, from a
buffer. What the processor paints on Android is drawn again under that region only (ADR-0078).

**On Apple systems the picture is in a surface that the compositor may be reading.** So surfaces
take turns: the one before the last, once nothing shows it, gets what it lacks from the one that
shows and then the new rows. There are two spare ones, and a third if the compositor is late to let
go. They are freed when the drawing rests.

### Texts and images (version 1.1)

A chart had to place the words of its axes beside the canvas, by numbers that were right for one
size of letters: 33 of the 234 lines of the first one.

**`text` writes a text at a point, and `measure_text` tells its size before.** A `TextStyle` has the
names that a `text` element has: `weight`, `letter_spacing`, `max_lines`. `text_align` and
`text_align_vertical` say how it lies to its point, and without them it starts there, on its
baseline, as on the canvas of a browser. `Start` is its left side, also for a text from right to
left: a canvas has places and no direction, and an Arabic label at its left edge would leave it. The
paint comes last, a color or a gradient, as for a path.

**It has the pixels of the text of an element.** The text system of the screen lays it out, with its
fonts, its cache of words and those for other languages. The same rasterizer draws the letters, at
the same quarters of a pixel, in the tone of their color on Android (ADR-0113), and emoji are the
same pictures. The corner of a text goes to a whole pixel, and its baseline to the one nearest to
the point. `measure_text` gives the size that the layout would give the element.

**Letters are as large as the user has them**, as in an element (ADR-0051). `measure_text` tells
that size, so what an app does with it is right for all: how much room an axis has, how a label is
kept inside, whether it would touch the one before it. The canvas itself does not grow, and
`text_scale()` in its height does that. `images::draw` writes letters as large as the app says. Its
image may be seen on another phone, and be drawn on a thread that knows nothing of the user.

**The letters of a text are put together in one bitmap**, how much of each pixel they cover, as soon
as it is written. A bitmap is an item of the drawing as a path is, so it is cut, faded and compared
as one, and what paints a drawing needs no fonts. The glyphs come from an atlas apart from that of
the scene, for nothing but the processor reads them. It is freed when the app is hidden or memory is
low.

**What stays the same is not made again.** A canvas keeps its texts from one drawing to the next.
One that says the same in the same style is found where it was the last time, and another takes the
memory of one that is gone.

**The bitmaps are for the scale that the drawing is painted at.** An element that is enlarged is
painted finer once it rests, and the function that draws runs again then, for that scale. It is told
by a signal that a canvas without texts and images does not make.

**`image` draws an `Image` into a rectangle, and `image_part` a part of it.** The edges go to whole
pixels, as for an element. It is resized once for each size that it shows at, and an image larger
than the canvas only where it shows.

**A screen reader says what is written on a canvas**, as one text, until the element has a label.
Tests find it in the same way.

### Changes far apart (version 1.1)

A number in a corner of the chart and a mark that moves had one box around both, which was most of
the chart: a frame took 39.8 million instructions, and takes 4.2 with a box for each. So there may
be up to four. Two are painted as one if that adds no more than 1,024 pixels, and 16 for each step
of the paths of the drawing. A pixel takes 14 to 32 instructions for each shape that covers it. A
step is followed once for each box, and takes some 240 in a shape that is filled and 810 in a line.

The regions go to the renderer apart, up to eight for an image. In a surface that Apple's compositor
reads they are written in one turn, and nothing between them is copied: 169,000 instructions for the
number and the mark of that chart, and not 1,090,000.

**Each canvas that changes keeps its picture**, up to 16 MB of them, which is more than the screen
of a phone takes, and always the last. Until version 1.1 only the last one was kept, so two charts
that followed one finger were painted whole in each frame: 97 million instructions, and now
8.4.

**It is painted in the memory of its image** (version 1.3), where the system does not share that. So
the app has a drawing once, nothing is copied from one to the other, and all canvases that change
keep their pictures. Before, a ring of 1,030 by 1,030 pixels took 4.1 MB twice.

### Changes inside of a path and of a clip (version 1.2)

The bars of a chart are one path, and a line that comes in is cut by a box that gets wider. As a
shape was the same or was not, both were painted whole in each frame of their way, half a second
long: 5.4 million instructions for 12 bars.

**Two paths are compared step by step.** What they cover differs only between each step of one and
its counterpart in the other: around any point outside of the box of their four ends, both paths
turn as often. A line that only goes on differs between its ends. So a bar that grows is painted at
its top. A stroke adds its reach to the box. Whole shapes are painted where the dashes of a line
move along, where a gradient goes over the box of the shape, and from the first step on that is of
another kind.

**Two groups are compared by what is in them**, and by what only one of them shows: the strips
between the two boxes that cut them.

**The boxes are joined by halves.** The picture is halved seven times, down to 128 cells, each with
the box of what changed in it. From the cells up, a part is painted as one box if that takes no
longer than the boxes of its halves. A box counts as 1,024 pixels, and two for each step of the
paths. No pixel is in two boxes, so a path is followed once and then cut to each of them. There are
up to 16.

One frame with the painter of Android, on average, in thousands of instructions:

| | Version 1.1 | Version 1.2 |
| --- | ---: | ---: |
| A line of 100 values comes in | 1,483 | 518 |
| A line of 1,000 values | 3,088 | 1,324 |
| 12 bars come in | 5,413 | 2,671 |
| 120 bars | 7,983 | 7,399 |
| One of 1,000 values changes | 11,227 | 2,346 |

The 120 bars are all of another height, so that most of the picture changes. Of what is left for 12
bars, three quarters are to copy one box around them all to the screen.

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
- **Letters as paths** (version 1.1), which the canvas could already paint. Each would be rasterized
  in each frame that paints it. There would be no emoji, and on Android other edges than those of
  the texts beside it.
- **The glyphs of the scene's atlas**, blended one by one as the drawing is painted. The painter
  would have to know the text system, and letters that no GPU reads would be sent to it.
- **Letters that stay as written**, with `text_scale()` left to the app. Most would forget it, and
  those who need large letters would get the smallest text of the screen (ADR-0051).
- **`above`, `below` and `middle`** in place of `text_align_vertical`. They are shorter, but a
  second set of names for what an element calls otherwise.
- **An image sampled as it is painted.** No copy of it, but its texels are read again whenever
  something moves over it, and one that shows smaller needs the mean of many for each pixel.
- **Joining the two nearest boxes until that no longer pays** (version 1.2). Boxes that come to share
  a pixel have to be joined too, and 90 small ones ended as three. To look at all pairs took 330,000
  instructions.
- **A path for each bar** (version 1.2). It saves 4 % where bars are apart. Where they touch, what is
  behind them shows between two that share a pixel.
- **What a large outline covers, added up some rows at a time** (version 1.3). That needs 1 MB and
  not 4 bytes for each pixel, but outlines of 1,000 by 1,000 pixels take 14 to 25 % longer on the
  M4.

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
- **A drawing that changes takes its memory more than once** until it rests for a second: up to five
  times on Apple systems, in the app and in surfaces that take turns, and twice on Android, in the
  app and in the thread that draws. What it is painted with takes 5 bytes for each pixel of the
  largest shape, and is freed too. The first change after that paints all of it.
- **Texts** (version 1.1). A frame in which a mark moves over the chart of a tide, 390 by 180 points
  at a scale of 3, in `Headless` on the M4, `--release`, medians of 400:

| | Instructions | Allocations |
| --- | ---: | ---: |
| Version 1.0, which has no texts | 4,438,673 | 50 |
| No texts | 4,096,577 | 38 |
| 8 labels that stay | 4,100,171 | 39 |
| 64 labels that stay | 4,232,476 | 42 |
| 8 that stay, and a number that changes | 4,231,083 | 42 |
| 8 that stay, and 8 numbers that change | 4,833,232 | 56 |

- **A number that changes takes seven times what one in an element does**, 72,000 instructions with
  nothing else on the canvas and not 10,000, for the processor paints all pixels around it. A frame
  with one takes 21 µs. A label that stays takes 2,100 instructions.
- **Each canvas has its bitmaps**, one byte for each pixel around a text and four for an image, as
  long as it is mounted.
- **A text cannot be turned** on a canvas, and has one style. An element with `rotate` beside it can
  be, and `rich` has several.
- **A finger that follows a chart needs to know where the chart is in its canvas**, once there are
  words beside it. `examples/drawing` tells it to a signal as it draws.

## Prior Art

- [The canvas of HTML](https://html.spec.whatwg.org/multipage/canvas.html): paths that are filled
  and stroked, one call after the other. There a call paints, and here it adds to a list.

## References

- [ADR-0025](adr-0025-images-as-pictures-with-a-texture-each.md),
  [ADR-0051](adr-0051-text-as-large-as-the-user-asks.md),
  [ADR-0062](adr-0062-icons-as-glyphs-and-drawings-from-svg.md),
  [ADR-0078](adr-0078-android-screens-as-surfaces.md),
  [ADR-0084](adr-0084-touches-as-they-come.md),
  [ADR-0113](adr-0113-letters-as-heavy-as-those-of-android.md)
- `crates/aratu-ui/src/canvas.rs`, `crates/aratu-ui/src/canvas/texts.rs`,
  `crates/aratu-ui/src/host/sketches.rs`, `crates/aratu-text/src/drawn.rs`,
  `crates/aratu-vector/src/changes.rs`, `crates/aratu-vector/src/paint/areas.rs`,
  `crates/aratu-vector/src/paint/painted.rs`, `crates/aratu-vector/src/bitmap.rs`,
  `crates/aratu-scene/src/images.rs`, `crates/aratu-metal/src/shared_image.rs`
- `examples/drawing`
