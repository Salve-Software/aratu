# ADR-0038: The interface font at its size

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.2

---

## Context

San Francisco changes with the size it is shown at. An axis of the font, `opsz`, goes from 17 to 96
points: small text gets wider and more open letters. A table, `trak`, says how much to spread them
at each size: 0.43 points tighter at 17, 0.38 looser at 28. Core Text applies both to the system's
font without being asked, so every app has them.

Aratu had neither. cosmic-text sets the weight axis alone and leaves the others where the font has
them, which is 28 points for `opsz`, and shapes as if the text had 12 points, where `trak` is zero.
Next to the same screen in UIKit, a preview of 14 points fit three more letters, and small text
looked tight.

## Decision

**A font with an optical size is held at each weight and size it is asked for,** its *cuts*: a size
under 17 takes the cut of 17, and one over it the nearest whole number. A word is shaped, and its
glyphs drawn, in its cut. This was done for the interface font alone, and is what every font has since
version 1.2 (ADR-0059).

**Spacing is added when a word is laid out, not when it is shaped.** The cache keeps a word once for
each cut (ADR-0023), so all of the text up to 17 points shares its words, and each size adds the
spacing it has.

**An italic is the system's own,** SF Italic, since version 1.2. It was the upright leaned by 14
degrees.

Roboto, on Android, has no such axis. Its italic is an axis of its own, `ital`.

## Alternatives Considered

- **Core Text for shaping and drawing on Apple systems.** It is right by definition. It would mean a
  second text system, with its own line breaking and metrics, for a difference that two numbers from
  the font close. It remains the way for what only it knows (ADR-0029).
- **Letter spacing alone**, with the shapes of 28 points. It gets the width of a line, but not the
  look of the letters, which is what the axis is for.
- **An option in cosmic-text for more axes.** The right place in the long run. It touches its font
  cache, its shaping and its rasterizer's keys, where here one crate draws one font.

## Consequences

A test compares the width of four strings with `CTLineGetTypographicBounds`, regular and bold, at
eleven sizes from 9 to 60 points. In the regular weight, up to 17 points, the widths are equal to
the last bit that is printed. At other sizes and in bold, sentences differ by less than 0.1%. A line
of capitals differs by up to 0.5% above 20 points: the font kerns some letters with the space beside
them, and words are shaped apart.

Doing it here costs less than cosmic-text did (MacBook M4, `--release`, `time_` tests, two runs
each): 10,544 glyphs of 549 rasters took 2.8 ms to shape, draw and place, against 3.6 to 4.2, and
the first label 0.15 ms against 0.26.

A size over 17 points has words of its own in the cache, where every size used to share them.

## Prior Art

- [`opsz`](https://learn.microsoft.com/en-us/typography/opentype/spec/dvaraxistag_opsz), in the
  specification of OpenType: the axis of the optical size.
- [`trak`](https://developer.apple.com/fonts/TrueType-Reference-Manual/RM06/Chap6trak.html), in
  Apple's manual of TrueType: the table of the spacing.

## References

- [ADR-0007](adr-0007-text-through-a-glyph-atlas.md),
  [ADR-0023](adr-0023-text-from-cached-words.md),
  [ADR-0029](adr-0029-color-glyphs-as-pictures-and-the-platforms-fallback.md),
  [ADR-0059](adr-0059-one-text-engine-over-harfrust.md)
- `crates/aratu-text/src/fonts.rs`, `crates/aratu-metal/tests/text.rs`
