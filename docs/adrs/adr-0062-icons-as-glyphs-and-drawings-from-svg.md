# ADR-0062: Icons as glyphs, and drawings from SVG

**Status:** Accepted
**Date:** 2026-12-22, amended 2026-12-27
**Version:** 1.5

---

## Context

An app had two ways to show an icon. A picture in one color and one size takes a texture, a draw
call of its own, and a file for each density. A font of icons takes a tool that makes one, and has
no strokes, which is how most sets of icons are drawn.

What draws the outlines of glyphs was already here (ADR-0058), and the atlas of masks takes the
color of each glyph when it is drawn. An icon asks for nothing else.

## Decision

**Shapes have a crate**, `aratu-vector`, with no dependencies. The rasterizer and the gradients of
color glyphs moved there from the text engine. A shape goes in a `PathCommand` at a time, whoever
tells it: a font, Core Text or an SVG. An outline may go over the ones before it, each with its own
rule for what is inside, and only what shows in an area is drawn. What reads SVG is another crate,
`aratu-svg` (version 1.5): it runs once for each drawing, so it is built for size.

**A line along a path is a few shapes**, all the same way around: one for each stretch without a
corner, one for each corner, one for each end. Where two are over one another they join, by the rule
that makes a letter of overlapping contours one letter. A curve is cut finer the wider its line is,
so that its outer side is as smooth, and each cut is square to the curve and not to the flat part
before it. A part that bends tighter than half the width of the line, where the inner side would go
backwards and cut a hole, is a rectangle with round joins. Dashes are cut from the flat parts, so
they bend and turn corners as the line does.

**A drawing is a tree of shapes and groups.** A group exists only for what its shapes cannot do
alone:

- **An area**, an upright box in which they show. Edges are cut at it as they are rasterized, which
  is exact and takes no memory. A clip or a mask of one box becomes an area, and disappears if it
  holds all that the group draws: Figma writes one of those around every frame, and the icons of
  Google one around every icon.
- **Stencils**: any other clip, by what it covers, and any other mask, by how light it is or by its
  alpha.
- **An opacity**, when there is more than one shape. One shape takes it as its own.
- **A filter** (version 1.5): steps that make other pixels of what the group painted, before the
  stencils cut it.

A group with stencils or an opacity is painted on a canvas as large as what it shows, which is then
cut and laid over the rest. An icon that has one takes its coverage from the alpha of that canvas.
Groups in groups may take four times the memory of the picture; past that they are painted without
their effect.

**The steps of a filter** (version 1.5) are those of SVG: blurs, offsets, what grows or shrinks,
matrices and tables of colors, one picture laid over another by what they cover, and eleven modes of
mixing them. `drop-shadow()` and `blur()` of CSS become the same steps. Most of a shadow is one
color and how much it covers of each pixel, so its steps work on one byte for each and not on four.
A blur is three averages in a row, which take as long however wide it is, and go down the rows, a
whole row at a time. SVG mixes colors as light unless it is told otherwise. That is done only where
a step works on the colors of the picture, which the shadows of Figma and of CSS do not. What is not
read, such as noise, leaves the picture as it was.

**An icon is a glyph.** `Icon::new(include_str!("back.svg"))` is a constant. The text engine keeps a
font of the icons it was asked for, each as wide and as tall as the text is large. `icon(BACK)` is a
text element that shows one:

- It is drawn once for each size, into the atlas, and shown in the draw call of the text around it.
- `color` and `font_size` are those of a text. The icon and its color may be closures, and a change
  of either changes one glyph of the scene.
- It grows with the text size the user asks for, and is drawn again when an element is enlarged.
- All that is painted in the SVG is in the one color. Opacity stays.

**An icon may be one of the system's.** `Icon::system("house")` is an SF Symbol, by its name. UIKit
or AppKit draws it, fitted in the same square, with lines as heavy as the `weight` of the text, and
from there it is a glyph as any other. There is no such set outside of Apple's systems, where it
shows nothing: an app for all of them has its own icons, and may take these where it follows the
system, as in a bar of tabs.

**An image in one color is a glyph too.** `image(source).tint(color)` paints all that shows of an
image in one color, as much as it covers, whatever it came from: an SVG, a photo, pixels or an icon
of the system, `ImageSource::system("house")`. What goes to the atlas is how much of each pixel of
the box it covers, after its `Fit` and its round corners, so each texel is one pixel. The color
changes as that of a text does, and no pixel is sent or drawn anew. A small file is read in the
frame that first shows it, as an icon is, and a large one on a worker thread. It stretches with a
box that changes size on its way, for which a layer now stretches its glyphs as it does its
pictures. The system gives each of its icons a size of its own beside a text, some wide and some
narrow, and `size_beside_text` tells it (version 1.4): in boxes of those sizes all the icons of a
bar have lines as thick as the others.

**An SVG is also an image.** `image(...)` takes one as it takes a PNG, and paints it in its own
colors on a worker thread, as large as its box in pixels. It is made anew for a larger box, where a
PNG would be stretched.

**The part of SVG that is read** is what sets of icons, logos and the tools that export them use:
paths, circles, ellipses, rectangles, lines and polygons; groups, transforms, `use`, and drawings
and symbols with a view box of their own; fills and strokes with caps, joins, miters and dashes;
both fill rules; opacity, clips and masks; linear and radial gradients that may take from one
another; lengths in percentages; the colors of CSS; `style`, and the rules of a `<style>` for a tag,
a class or an `id`. What is broken is read as far as it goes. Groups are read 48 deep, and 20,000
tags and a million steps of a path or dashes are drawn at most, whatever names itself.

## Alternatives Considered

- **`resvg` with `usvg` and `tiny-skia`.** They read all of static SVG. They also bring a second
  rasterizer, a parser of XML, one of CSS, and their own shapes of text.
- **A macro that reads the SVG as the app is built.** It takes 6 µs to read an icon, once.
- **An icon as a path the GPU fills or a distance field.** The first takes a pipeline and draw calls
  that text does not need. The second rounds corners, or takes three channels and a tool.
- **The outline of a stroke as one contour on each side.** The inner side crosses itself at sharp
  corners and tight curves, where it goes around the other way and cuts holes. It is what a stretch
  without either has.
- **Blurs by weights for each pixel.** The one of Figma's that covers a card 300 points wide would
  add some 200 pixels up for each.
- **Every clip as a stencil.** Of the 53 clips and masks in the drawings below, 35 hide nothing, 4
  are boxes and only 14 need a stencil.
- **A canvas of coverage alone for icons with groups.** It takes a quarter of the memory for what is
  done once for each icon and size, and a second painter.
- **Only the icons of the systems.** Their licenses keep SF Symbols on Apple's.
- **An image in one color as a picture whose pixels are painted in it.** Each color takes pixels, a
  texture and a draw call of its own, and one that changes on its way is painted and sent for each
  frame.
- **A color in the picture that the shader applies.** Core Animation has none for the contents of a
  layer, so it would paint the pixels anyway.
- **The outlines of SF Symbols**, to draw them here. The systems tell them to nobody.

## Consequences

659 drawings, the ones of Chrome's developer tools and of pdf.js, those Apple's maps show and logos
of packages, were painted at 96 pixels here, by Chrome 159 and by macOS 26.6.2 (`NSImage`). How much
they differ, as a part of the ink:

|                       | Median | 90 in 100 | 95 in 100 | More than 1% |
| --------------------- | ------ | --------- | --------- | ------------ |
| From Chrome, in 1.0   | 0.26%  | 0.63%     | 1.35%     | 41 drawings  |
| From Chrome, in 1.1   | 0.26%  | 0.60%     | 0.88%     | 26           |
| From macOS, in 1.0    | 0.02%  | 0.23%     | 3.73%     | 50           |
| From macOS, in 1.1    | 0.02%  | 0.15%     | 0.69%     | 29           |

What still differs has text, an animation, a filter or a blend mode, which were not read then; or
macOS draws it unlike Chrome, as masks of alpha. 63 small drawings, one for each thing that is read,
differ from Chrome by less than 1%, but for dashes on curves, whose length Chrome measures with less
care, and dots with square ends, which it does not turn with the line.

As icons, 628 of them differ from macOS by 0.13% at the median and 0.47% in nine of ten.

Reading an icon takes 4.2 µs and drawing it 4.8 µs, at 48 pixels on a MacBook M4; one of lines, 7
and 15 µs. A drawing in colors takes 6 and 17 µs at 96.

An SF Symbol takes 0.13 to 0.37 ms on the same Mac, and 2.5 to 4.7 the first time that it is asked
for. The system takes 33 µs to tell the size of one, which is asked once. The first of all takes 48
ms, and 50 in the simulator of an iPhone, in which the system opens its icons.

In a screen with 120 icons, of 20 drawings, all of them are there with the first frame, which takes
0.36 ms and not 0.27. As pictures in colors they come a frame or two later. Another color for the
120 takes 7 µs.

Glyphs come out as before, texel by texel, in the same 2.5 µs each.

The library of `examples/mail`, which now has four icons, went from 2,649,896 to 2,707,352 bytes,
and from 1,000,156 to 1,023,896 compressed.

Lines cost less than before, for a stretch without corners is one outline and an icon of many lines
is swept once for each of them only where it is: 15 µs and not 63, in the drawings that have lines.

The library of `examples/mail` for Android went from 3,151,776 to 3,206,816 bytes with groups,
dashes and the colors and rules of CSS, and from 1,684,537 to 1,715,679 compressed.

44 drawings with filters, one for each step and each mode, differ from Chrome 159 by 0.2% of their
ink at the median and by 0.42% in nine of ten. The most, 2.3%, is a filter in a group that is
turned, which Chrome makes straight and turns then. A shadow of Figma's in a picture of 1,200 by
1,200 pixels takes 13 ms on an M4 that did other work, and a blur of all the colors 35, on the
worker thread that paints the picture.

Patterns, markers, pictures and text in an SVG are left out, and so are animations, and of the
filters noise, lamps, tiles and what is moved by the colors of another picture. The code of the
filters is 38 KB, in each app. Built for size, what reads SVG has 51 KB and not 74, and an icon is
read in 1.9 µs and not 2.1.

An icon as large as a screen is a mask in the atlas as large as that, and so is an image in one
color, up to 2,048 pixels a side. A larger one is stretched from there. What is stretched has soft
edges until it is drawn anew at its size, where a picture has sharp ones.

## Prior Art

- [SVG 2](https://www.w3.org/TR/SVG2/): what a drawing says, and how it is painted.
- [`feGaussianBlur`](https://drafts.csswg.org/filter-effects-1/#feGaussianBlurElement): three
  averages in a row for a normal distribution, as wide as the specification gives them.
- [resvg](https://github.com/linebender/resvg), the first of the alternatives above.

## References

- [ADR-0025](adr-0025-images-as-pictures-with-a-texture-each.md),
  [ADR-0045](adr-0045-fingers-pinches-and-an-element-that-enlarges.md),
  [ADR-0058](adr-0058-glyphs-drawn-by-a-rasterizer-of-our-own.md),
  [ADR-0059](adr-0059-one-text-engine-over-harfrust.md)
- `crates/aratu-vector/src`, `crates/aratu-svg/src`, `crates/aratu-text/src/icons.rs`,
  `crates/aratu-image/src/svg.rs`, `crates/aratu-image/src/coverage.rs`,
  `crates/aratu-ui/src/host/pictures/shapes.rs`, `crates/aratu-metal/src/symbols.rs`
