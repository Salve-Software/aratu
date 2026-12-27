# ADR-0058: Glyphs drawn by a rasterizer of our own

**Status:** Accepted
**Date:** 2026-12-22
**Version:** 1.2

---

## Context

A glyph is drawn once, on the CPU, before it stays in the atlas (ADR-0007). Two crates did it:
swash, inside cosmic-text, for most fonts, and `zeno` with outlines from `skrifa` for the interface
font of Apple systems (ADR-0038) and for the clips of color glyphs (ADR-0029). swash reads fonts with
a parser of its own, and has its own PNG decoder and its own fitting of outlines to pixels.

The Android library of `examples/mail` had 3.25 MB, and by symbols `zeno` was 218 KB of it, swash 23
and the inflater of its PNGs 16. The library is the point where the app is far behind Views, which
come with the system.

## Decision

**`raster.rs`, some 200 lines, draws every outline.** `read-fonts` walks the font's outline and calls
the rasterizer with each point, which it maps to pixels, leaning and off its pixel as the glyph is to
be. Curves become lines never further than 0.04 pixels from them. Their points are a little outside
of the curve and their middles a little inside, so that the lines have the area of the curve. Each
edge adds, in every column it crosses, how much more the pixels below it are covered than the ones
above; one sum down each column then gives the coverage of every pixel, for as many columns at once
as the processor takes. The area is exact for straight edges, contours that lie over each other join,
and no edge has to be sorted. The memory for edges, sums and texels is kept from one glyph to the
next.

**Outlines are drawn as the font has them,** and no longer fit to rows of pixels by the font's
instructions, as swash did for fonts with no optical size. Phones have not done so for years.

**Pictures of color glyphs are read here** (`bitmap.rs`): the PNG nearest to the size, where the font
says it goes. Whoever makes the `TextSystem` tells it how to decode one, and `aratu-ui` gives it
`aratu-image`. Core Text still draws the ones in Apple's own format.

The crate that read the outlines was `skrifa` until version 1.1, when cosmic-text left (ADR-0059). Its
code to run the instructions of fonts, some 80 KB, went with it.

## Alternatives Considered

- **`ab_glyph_rasterizer`**, the same idea in a crate. A dependency for the part that is 100 lines,
  without the box of the glyph or what is kept between glyphs.
- **`zeno` with outlines from `skrifa` for all fonts.** It takes swash away and leaves the larger
  part.
- **Android's own rasterizer, through a `Bitmap` and a `Canvas`.** Nothing to carry, a call through
  JNI for each glyph, a copy of its pixels, and `drawGlyphs` only from API 31.
- **Sums along each row**, until version 1.2. Each pixel needs the one to its left, so the processor
  took them one by one.
- **Outlines drawn by the GPU.** Every glyph on every frame, or an atlas all the same. A glyph takes
  a microsecond here, once.
- **Keeping the instructions of fonts**, which `skrifa` could run. It would matter on desktop displays
  of one pixel to the point, which only Linux and Windows still have.

## Consequences

MacBook M4, `--release`, 94 letters and signs of San Francisco, Times New Roman and Arial at 22 to 90
pixels. "Off" is the mean over all pixels against the same outline drawn 16 times as large, of 255:

| | `zeno` | `raster.rs` |
| --- | ---: | ---: |
| A glyph of 22 to 45 pixels, with its outline, µs | 1.3 to 2.3 | 0.65 to 1.3 |
| The same at 90 pixels, µs | 3.0 to 4.1 | 2.4 to 2.9 |
| Off, at 22 pixels | 1.06 to 1.36 | 0.40 to 0.57 |
| Furthest off, Times New Roman and Arial | 20 to 27 | 4.6 to 5.7 |

Both are off by up to 101 of 255 on a pixel or two of San Francisco, where contours of the variable
font cross inside a pixel: each one's area counts, up to a whole pixel, and not their union.

Version 1.2 takes 20,400 instructions for a letter where 1.1 took 37,300, the mean of 94 letters in
five fonts at 22 to 102 pixels, and is off by 0.20 to 0.40 at 22 pixels where it was by 0.39 to 0.57.
Shapes over each other, as in icons, take from the same to 2.3 times less. The first time that
`examples/mail` opens a message, most of what it does is to draw letters.

Four styles of 60 lines, 806 glyphs, are drawn and placed in 2.3 to 2.6 ms where it took 3.6 to 4.6.
The library of `examples/mail` went from 3,251,560 to 2,919,936 bytes, and compressed, as a store
sends it, from 1.18 to 1.08 MB (`xz`).

Text on a display of one pixel to the point has softer stems than with the font's instructions.

## Prior Art

- [How the stb_truetype Anti-Aliased Software Rasterizer v2
  Works](https://nothings.org/gamedev/rasterize/), by Sean Barrett: the exact area of each pixel
  that is covered, from the signed areas of the edges.
- [font-rs](https://github.com/raphlinus/font-rs), by Raph Levien: edges that go at once into a
  dense buffer, and one sum over it. Here the sum goes down the columns.

## References

- [ADR-0007](adr-0007-text-through-a-glyph-atlas.md),
  [ADR-0029](adr-0029-color-glyphs-as-pictures-and-the-platforms-fallback.md),
  [ADR-0038](adr-0038-the-interface-font-at-its-size.md),
  [ADR-0059](adr-0059-one-text-engine-over-harfrust.md)
- `crates/aratu-vector/src/raster.rs`, `crates/aratu-text/src/bitmap.rs`
