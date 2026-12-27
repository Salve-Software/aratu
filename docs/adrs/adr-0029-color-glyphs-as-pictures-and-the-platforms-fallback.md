# ADR-0029: Color glyphs are pictures, and fonts fall back as the platform does

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.4

---

## Context

The glyph atlas holds coverage masks tinted by the text's color (ADR-0007). Emoji come from fonts
that keep colors, so they were dropped: a label with one showed a gap. When a text needed a
glyph the interface font lacks, the text system loaded every font on the system and shaped again.
On iOS and Android that found nothing: the font database looks in no folder of either, so any
text beyond the interface font showed blank.

Each platform keeps emoji its own way: PNG bitmaps in `sbix` on macOS, bitmaps in a format of
Apple's (`emjc`) on iOS, vector layers (`COLR` version 1) on Android 17.

## Decision

**Color glyphs are pictures.** A glyph rasterized in color becomes an `Image` of the scene,
premultiplied once, and the label places it as a picture beside its glyphs. Every backend draws it
through the image path (ADR-0025) with no new shader, atlas or conformance case.

- One image serves every subpixel offset of the glyph, on whole pixels: positions a quarter of a
  pixel apart would otherwise rasterize the same emoji up to four times.
- In a layer, pictures paint under glyphs. Text does not overlap itself, so an emoji looks the
  same as if it were a glyph.
- Images of color glyphs no layer shows leave once there are 4 MB of them (version 1.1, ADR-0031).

**Vector layers are painted here.** `aratu-text/src/color.rs` implements the `ColorPainter` of
`read-fonts`, which walks the paint graph; each clipped outline is rasterized, by the crate itself
since version 1.3 (ADR-0058), and the painter fills solids and linear, radial and sweep gradients
and composites layers with the W3C modes, in f32 premultiplied sRGB. Clips keep only the rectangle
they cover. It is portable and needs nothing from the system.

**Bitmaps the text system cannot read go to the platform.** A PNG is found by the crate and decoded
by `aratu-image`, and by swash before version 1.3; the emoji of macOS are such, and those of Android
were up to version 12. For any other bitmap, as `emjc`, Core Text draws the glyph into a
premultiplied one, from a font opened once per file, face and size.

**Missing glyphs load the font Core Text falls back to.** `aratu_metal::fonts` finds the parts of a
text that the system font has no glyph for and asks Core Text which font it would use for each; the
text system loads those alone. Every font on the system is loaded only where the platform names none.

**On Android the system's matcher names them, since version 1.2.** `aratu_android::fonts` asks
`AFontMatcher` (API 29), for the family `sans-serif` and the user's languages, which font covers each
run of the text: the order of `fonts.xml`, and the Japanese, Korean or Chinese cut of Han for the
language. A file already loaded, as the interface font is, is not loaded again.

**The weight, the slant and the size are part of the question, since version 1.4,** and the axes the
system would set part of the answer (ADR-0059). Core Text also tells the outlines of the fonts that
have none we can read.

The text crate receives these as the functions of an `aratu_fonts::Platform`, set by the UI host from
what the shell offers, so it stays free of platform code and of `unsafe`.

## Alternatives Considered

- **A color atlas beside the mask atlas.** One draw call for any number of distinct emoji, at the
  cost of a second atlas, a branch in the glyph shader and an exception in the tinted atlases of
  the layer path. Worth it if screens show dozens of distinct emoji at once.
- **Decoding `emjc`.** The format is undocumented and wraps LZFSE data with its own filters.
- **Drawing Android emoji with `android.graphics` through JNI.** Exact, but it brings a bridge the
  text system does not otherwise need, for pixels it can paint itself.
- **tiny-skia as the rasterizer.** It has gradients and blending ready; zeno and skrifa were
  already in the build through cosmic-text, and the painter on top of them is about 790 lines.
- **Drawing every color glyph through Core Text.** Consistent with native apps, but emoji on
  Android need swash anyway, and macOS draws well without it.
- **Keeping every font as the fallback.** Simple, but the first emoji or CJK text pays for all.
- **Reading `fonts.xml` ourselves.** Its families, languages and variants are the matcher's to
  read, and it moved between versions of Android (`font_fallback.xml`).

## Consequences

First text of each script after the interface font (M4, macOS 26.6.2, a probe around the text
system, the last two of three runs):

| First text | Every font | Core Text's fallback |
| --- | ---: | ---: |
| 🎉 | 10 to 14 ms | 2.3 to 3.1 ms |
| 日本 | 11.2 to 11.4 ms | 3.8 to 4.3 ms |
| مرحبا | 10.4 to 27.3 ms | 2.4 to 2.7 ms |

The first of the three runs, with the font files less cached, took 67 ms for the emoji with
every font and 10 ms with the fallback; loading every font took 207 ms in another cold run.
`examples/form`, whose title has an emoji, reached its first frame in 106 ms instead of 131 ms
(`bench/ab.py`, 5 interleaved runs) with the same peak memory of 20 MB; the probe alone showed
Core Text costing 3 MB of resident memory more, which an app already pays through AppKit or
UIKit.

Emoji draw on macOS, on the iOS 27.0 simulator and on the Android 17 emulator. Painting one from
the Android font takes 22 to 55 µs at 45 pixels and 52 to 89 µs at 96 (five emoji, M4), and
happens once per emoji and size. Keeping clips and fills to the rectangle they cover took it from
37 to 167 µs, with identical pixels. A font test built with fontTools covers each brush, a
composite layer, a transform, version 0 layers and a glyph with no clip box; an entry that asks for
the color of the text is painted black.

Before version 1.2, on Android, the first text beyond the interface font loaded every font in
`/system/fonts`, 208 files and 63 MB on the Android 17 emulator. `examples/form`, whose title has
an emoji, mounted its first screen in 3.6 to 9.3 ms then, and in 0.8 to 1.6 ms with the matcher,
which loads the emoji font alone (cold starts in turns, three of each twice, by the `mount` part
of the system's trace; one of the matcher's took 29.1 ms). The first start after an install
took 24.2 and 28.6 ms against 14.2. Japanese, Korean, Chinese and emoji written in a field drew.

Each distinct emoji and size keeps an image and, on Metal, a texture while it is shown, and up to
4 MB of the others.

## Prior Art

- [`COLR`](https://learn.microsoft.com/en-us/typography/opentype/spec/colr), in the specification of
  OpenType: the graph of paints of a color glyph.
- [Compositing and Blending](https://drafts.csswg.org/compositing-1/), by the W3C: the modes in
  which its layers are put together.

## References

- [ADR-0007](adr-0007-text-through-a-glyph-atlas.md)
- [ADR-0023](adr-0023-text-from-cached-words.md)
- [ADR-0025](adr-0025-images-as-pictures-with-a-texture-each.md)
- [ADR-0059](adr-0059-one-text-engine-over-harfrust.md)
- `crates/aratu-text/src/color.rs`
- `crates/aratu-metal/src/fonts.rs`, `crates/aratu-android/src/fonts.rs`
