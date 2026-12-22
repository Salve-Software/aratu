# ADR-0062: Icons as glyphs, and drawings from SVG

**Status:** Accepted
**Date:** 2026-12-22
**Version:** 1.0

---

## Context

An app had two ways to show an icon. A picture in one color and one size takes a texture, a draw call
of its own, and a file for each density. A font of icons takes a tool that makes one, and has no
strokes, which is how most sets of icons are drawn.

What draws the outlines of glyphs was already here (ADR-0058), and the atlas of masks takes the color
of each glyph when it is drawn. An icon asks for nothing else.

## Decision

**Shapes have a crate**, `aratu-vector`, with no dependencies. The rasterizer and the gradients of
color glyphs moved there from the text engine. A shape goes in a `Step` at a time, whoever tells it:
a font, Core Text or an SVG. An outline may go over the ones before it, each with its own rule for
what is inside, and only what shows in an area is drawn.

**A line along a path is many small shapes**, all the same way around: one for each part, one for each
corner, one for each end. Where two are over one another they join, by the rule that makes a letter of
overlapping contours one letter. The edges they share cancel out. A curve is cut finer the wider its
line is, so that its outer side is as smooth.

**An icon is a glyph.** `Icon::new(include_str!("back.svg"))` is a constant. The text engine keeps a
font of the icons it was asked for, each as wide and as tall as the text is large. `icon(BACK)` is a
text element that shows one:

- It is drawn once for each size, into the atlas, and shown in the draw call of the text around it.
- `color` and `font_size` are those of a text. The icon and its color may be closures, and a change of
  either changes one glyph of the scene.
- It grows with the text size the user asks for, and is drawn again when an element is enlarged.
- All that is painted in the SVG is in the one color. Opacity stays.

**An SVG is also an image.** `image(...)` takes one as it takes a PNG, and paints it in its own colors
on a worker thread, as large as its box in pixels. It is made anew for a larger box, where a PNG
would be stretched.

**The part of SVG that is read** is what sets of icons, logos and the tools that export them use:
paths, circles, ellipses, rectangles, lines and polygons; groups, transforms and `use`; fills and
strokes with caps, joins and miters; both fill rules; opacity; linear and radial gradients that may
take from one another; `style`, and classes in a `<style>`. What is broken is read as far as it goes.
Groups are read 48 deep and 20,000 tags are drawn at most, whatever names itself.

## Alternatives Considered

- **`resvg` with `usvg` and `tiny-skia`.** They read all of static SVG. They also bring a second
  rasterizer, a parser of XML, one of CSS, and their own shapes of text.
- **A macro that reads the SVG as the app is built.** It takes 6 µs to read an icon, once.
- **An icon as a path the GPU fills or a distance field.** The first takes a pipeline and draw calls
  that text does not need. The second rounds corners, or takes three channels and a tool.
- **The outline of a stroke as one contour on each side.** It has fewer edges. The inner side crosses
  itself at sharp corners and tight curves, where it goes around the other way and cuts holes.
- **The systems' own icons, as SF Symbols.** Their license keeps them on Apple's systems.

## Consequences

628 icons were drawn at 48 pixels here and by macOS 26.6.2 (`NSImage`): the ones of Chrome's
developer tools and of pdf.js, and those Apple's maps show. Half differ by less than 0.13% of the ink
and nine in ten by less than 0.5%. 659 drawings in their colors at 96 pixels: 0.02% and 0.23%. In what
differs more, macOS leaves out opacity where no fill is written, or misplaces a `use`; or the SVG has
a mask or a filter, which are not read here.

Reading an icon takes 6 µs and drawing it 10 µs, at 48 pixels on a MacBook M4. A drawing in colors
takes 38 µs, both together, at 96.

Glyphs come out as before, texel by texel, in the same 2.5 µs each.

The library of `examples/mail`, which now has four icons, went from 2,649,896 to 2,707,352 bytes, and
from 1,000,156 to 1,023,896 compressed.

Masks, clips that are not the whole box, filters, patterns, dashes and text in an SVG are left out. A
mask that cuts something leaves it whole.

An icon as large as a screen is a mask in the atlas as large as that. Such a drawing is an image.

## References

- [ADR-0025](adr-0025-images-as-pictures-with-a-texture-each.md),
  [ADR-0045](adr-0045-fingers-pinches-and-an-element-that-enlarges.md),
  [ADR-0058](adr-0058-glyphs-drawn-by-a-rasterizer-of-our-own.md),
  [ADR-0059](adr-0059-one-text-engine-over-harfrust.md)
- `crates/aratu-vector/src`, `crates/aratu-text/src/icons.rs`, `crates/aratu-image/src/svg.rs`
- [SVG 2](https://www.w3.org/TR/SVG2/)
