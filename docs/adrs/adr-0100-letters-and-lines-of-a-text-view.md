# ADR-0100: Letters and Lines of a TextView

**Status:** Accepted
**Date:** 2026-12-25
**Version:** 1.1

---

## Context

The same words of the same size in Roboto are not as wide in Aratu as in a `TextView`, and a longer
text has other words in its lines. A `TextView` lays its letters out at whole pixels, on every
screen, and it does not fill one line after the other. Its texts of three lines and more are broken
by the optimal breaker of minikin, which looks at the whole paragraph. A screen that has to be the
one of an app made of views was off by a line of text here and there, and with it everything under
that text.

What Android 17 does, measured with an app that asks its `TextView`s:

- A letter is measured at the size in pixels **without its fraction**: 14 points on a phone of 2.625
  pixels a point are 36.75 pixels, and count as 36. Its width is rounded to 1/64 of a pixel and then
  to a whole one. The kerning is added after that, in parts of 1/256 of a pixel.
- It is drawn at the **nearest** whole size, 37 pixels, if its font asks for whole sizes in `head`,
  as Roboto does. It starts at the pixel nearest to its place.
- A row in the middle or at the end of its room starts at a whole pixel too.
- The rows of a paragraph are those with the least cost together. A row costs the square of the
  pixels left in it, and as much as the size times the width, so that there are few. The last one
  may have any width. A break inside a word costs more than any room.
- A word with a hyphen is not broken after it, as that is a part of the hyphenation of Android,
  which is off. A cut text keeps the space before its ellipsis.

## Decision

**Two options of a text, off by default**, for a screen that has to have the pixels of a `TextView`:

- `snap_letters` gives letters the widths and the places above.
- `optimal_line_breaks` chooses the rows of a paragraph together, breaks no word at a hyphen, and
  keeps the space before an ellipsis.

**The words in the cache stay in units of the font.** A style that snaps has the kerning apart from
the width of the letter, and what a letter takes in pixels is worked out when a word is measured or
placed. Measuring, drawing, carets, selections and links go through the same function.

**Rows are chosen together only from the third on.** With up to two rows, one after the other gives
the same ones, for the last may have any width. It is tried first, and most texts end there.

**A text of optimal lines takes all the width that it is given** when it wraps, as a `TextView`
does. In less room its best rows may be others, so it cannot be as narrow as its widest row.

**A text that is drawn larger than it was laid out**, in an element that grew, is placed between
pixels as any other.

## Alternatives Considered

- **Snapped letters for every text on Android.** Letters that stand between pixels are closer to
  what their designer drew, and do not jump as a text grows. An app that is not compared with views
  is better off with them.
- **One option for both.** Lines that end near each other are worth having in an app that does not
  want its letters at whole pixels. Browsers have them as `text-wrap: pretty`.
- **To ask Android for the lines**, with `LineBreaker` or a `StaticLayout`. Each text would go
  through JNI, and the letters between two calls of the same text would still have to be placed.
- **Words in the cache by size in pixels**, so that nothing is rounded twice. Every size of a font
  would have its own words, and a new one takes ten times as long as one that is known.
- **The range of widths that keep the rows**, as for greedy lines. The cost of each choice changes
  with the width, so the rows hold only at the width they were chosen for. A text whose width
  changes in every frame is broken in every frame, which takes 17 ns a word.

## Consequences

Android 17, Roboto, 2.625 pixels a point:

- The width of a letter is the same in 46,243 of 46,248 cases: 94 letters from 8 to 130 pixels, in
  four weights.
- The lines are the same in 38,383 of 38,400 paragraphs of random words: ten sizes from 25.5 to 73.5
  pixels, four weights, 120 to 1,050 pixels of room, whole or cut after one, two or three lines.
- In 36 texts of six sizes and two weights, 4.1% of the ink was off, where it is 80% without the
  option. Most of that was the weight of the letters, which are now as heavy as those of Android
  (ADR-0113): 0.6% is left with it.

MacBook M4, `--release`, San Francisco:

| | Neither | `snap_letters` | `optimal_line_breaks` |
| --- | ---: | ---: | ---: |
| A word that is in the cache | 24 ns | 30 ns | 25 ns |
| Breaking a word into rows, texts of 50 words | 0.7 ns | 0.7 ns | 17 ns |
| Placing a letter to be drawn | 8.8 ns | 12 ns | 8.9 ns |

- A text that asks for neither takes what it took: the same 368 bytes, and 1% more instructions
  to be laid out.
- A letter has one picture in the atlas, and not two, as it never starts between pixels.
- What is not the same comes from two things. A `TextView` also counts the ink that goes over the
  width of a letter, which matters in a row with less than a pixel left, and makes some texts of one
  line a pixel wider. In weights other than regular its kerning has fractions of a unit of the font,
  and ours has whole units.
- Web addresses are broken where Unicode says, and not at the signs that Android prefers.

## Prior Art

- D. E. Knuth and M. F. Plass,
  [Breaking paragraphs into lines](https://doi.org/10.1002/spe.4380111102), 1981: lines chosen for
  the whole of a paragraph.
- [`OptimalLineBreaker`](https://android.googlesource.com/platform/frameworks/minikin/+/refs/heads/main/libs/minikin/OptimalLineBreaker.cpp)
  of minikin, whose lines these are.
- [`text-wrap-style: pretty`](https://drafts.csswg.org/css-text-4/#valdef-text-wrap-style-pretty) in
  CSS.

## References

- [ADR-0023](adr-0023-text-from-cached-words.md),
  [ADR-0059](adr-0059-one-text-engine-over-harfrust.md),
  [ADR-0093](adr-0093-rows-as-tall-as-their-font.md),
  [ADR-0099](adr-0099-words-put-together-from-pairs-of-letters.md),
  [ADR-0113](adr-0113-letters-as-heavy-as-those-of-android.md)
- `crates/aratu-text/src/pixel_grid.rs`, `crates/aratu-text/src/lines/optimal.rs`
