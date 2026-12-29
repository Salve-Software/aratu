# ADR-0113: Letters as Heavy as Those of Android

**Status:** Accepted
**Date:** 2026-12-25
**Version:** 1.0

---

## Context

A letter of Aratu covers each pixel by as much as its outline does. iOS and macOS draw theirs like
that, and Android does not: its dark letters have lighter edges, and its light ones heavier. Beside
a `TextView` the dark texts of Aratu looked bolder, and the white ones of a button thinner.

What Android 17 does, from the pixels of a word in 262 colors:

- The color of a text is mixed with its opposite in a gamma of 1.4, where a screen would mix them
  as they are. A pixel that is half covered counts as 39% in black and as 61% in white.
- There are eight tones, from black to white, and all the colors of a tone get the same letters.
  Three bits of each channel count, weighed 54, 183 and 19 for red, green and blue. This was right
  for all of 5,832 colors.
- How clear the color is does not count, and neither does what is under the text.

## Decision

**The weight is in the picture of a letter.** It is rasterized as before, and each of its pixels
goes through a table of the tone before it is put in the atlas. Drawing does not change, so the
processor, Vulkan and the surfaces of the system show the same letters at the cost they had.

**A letter has a picture for each tone** in which it is seen. The tone is found once for a text, and
once for each letter of a text with parts in more than one color.

**It is part of the platform**, as `letter_gamma`: 1.4 on Android, and none elsewhere. There is no
option to turn it off. It is how texts look in every app of the phone, unlike letters at whole
pixels, which Aratu only has for who asks (ADR-0100).

**A new color of the same tone only repaints the letters.** One of another tone emits them again,
which happens at most seven times on the way from black to white.

**Icons, emoji and lines under a text are left as they are**, for Android draws them as shapes and
as pictures.

## Alternatives Considered

- **In the shaders.** One picture would do for all colors, and the tone would be exact. Each pixel
  of a text would then cost more in each frame, in the shader of Vulkan and in the loops of the
  processor, and a letter is drawn far more often than it is rasterized.
- **A picture for each color.** It would be exact too, and a color that changes in each frame would
  rasterize its letters in each frame.
- **Lighter outlines**, by a fraction of a pixel. Letters would be the right ones in one size.
- **The same on iOS.** UIKit draws the plain coverage, which is what Aratu has there.

## Consequences

"Sage&" at 36 pixels in Roboto, against the same on Android 17, as a part of its ink:

| Color | Before | After |
|---|---:|---:|
| Black | 6.1% off | 0.9% |
| White | 5.1% off | 0.9% |
| 262 colors | 3.0% off | 0.9% |

What is left comes from how a pixel is covered: Skia counts it in steps, and Aratu by its area.

- Nothing changes in a frame. A text that is put on the screen takes one instruction more for each
  letter, 0.07% of a row.
- The first picture of a letter takes 2.2 µs on the M4, and took 2.1. The first 94 letters of an app
  take 130 µs with the table of their tone, and took 124.
- Texts in more tones fill more of the atlas. Of five examples `chat` has the most of them: 182 KB
  of letters where it had 137. `components`, `notes` and `shopping` have as much as before.
- A text that turns from gray to white in an animation is emitted again at each tone, and its
  letters are rasterized the first time. An icon only changes its color.

## Prior Art

- [`SkMaskGamma`](https://skia.googlesource.com/skia/+/refs/heads/main/src/core/SkMaskGamma.h) of
  Skia: tables that change the coverage of a letter by the luminance of its color.
  [Android builds it](https://android.googlesource.com/platform/external/skia/+/refs/heads/main/android/include/config/SkUserConfig.h)
  with a gamma of 1.4 and no contrast.

## References

- [ADR-0003](adr-0003-sdf-quads-and-gamma-space-blending.md),
  [ADR-0100](adr-0100-letters-and-lines-of-a-text-view.md)
- `crates/aratu-text/src/tones.rs`, `crates/aratu-text/src/glyph_cache.rs`
