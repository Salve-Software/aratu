# ADR-0023: Lay out text from cached words

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.4

---

## Context

Creating 1,000 rows of two labels took 10 ms on an M4, and three quarters of it was text. A
profile of the loop put 52% of the samples in cosmic-text shaping, 16% in laying the same lines
out again when taffy's measure callback asked for another width, and 5% in SipHash on raster
keys. Each label owned a cosmic-text `Buffer`: its text, an attribute list, a bidi analysis, the
shaped words, an ellipsis shaped for every line and the laid-out glyphs, at roughly 200 bytes per
glyph. Nothing was shared between two labels with the same words.

Interface text repeats. Button titles, field names and common words come back on every screen
and in every row of a list; names and numbers do not. Browsers and Android cache shaping per word
for that reason.

## Decision

Text is laid out by `aratu-text` itself (`lines.rs`):

- The text is split at line endings, and each line into words at the break opportunities of
  `unicode-linebreak`. A word takes the space after it, and any other white space is a word of its
  own (version 1.4).
- A word is shaped alone and kept in a cache keyed by its text (`words.rs`). A glyph is 16 bytes:
  glyph id, the font it is of, and advance and offsets in ems, so one entry serves every font size.
- The cache has two generations of up to 2,048 words. A word found in the older one moves to
  the younger; when the younger is full it becomes the older and the previous older one is
  dropped. When a font is added, the words that had a letter in none are forgotten.
- A paragraph keeps the width of each word. Lines are broken greedily: word by word, cluster by
  cluster for a word wider than the line, and the white space before a break left out of both lines.
- A width that every unwrapped line fits in keeps the unwrapped lines.

Until version 1.3, text with a right-to-left run, a tab, a bidi control or a separator inside a line
was laid out by cosmic-text, which also shaped the words. Now every text comes this way, and
HarfRust is called directly (ADR-0059).

### Styles (version 1.1)

A cache key is one private-use character for the font style, then the word: the same word in
regular and bold is two entries. A weight sets the `wght` axis of the system font, which is
variable; a font with no italic is leaned as it is drawn. Lines are aligned across the
paragraph's width, or across its widest line when it has none. `max_lines` keeps that many lines
of the whole paragraph, line endings included; the last one keeps the glyphs that fit before an
ellipsis, without trailing white space. The ellipsis is shaped as a word of the same style.

### Texts that change (version 1.2)

A text of 512 bytes or more that is given another is compared with it, and only its own lines with
the difference are cut into words again, taken from the cache and broken into rows. The words, lines
and rows after them are shifted. What comes back names the rows that are not as they were, and only
those are drawn again (ADR-0040). A text whose number of rows changed is drawn again whole, as
everything below has moved.

Breaking a line is a series of questions, whether a width fits in the limit, and for every limit
between the widest that fit and the narrowest that did not the answers are the same. Each line keeps
that range. The layout asks for the size of a text in the room there is and then gives it the width
it takes up, which is another limit with the same rows, and nothing is broken again. A size asked
at a width that gives other rows is worked out aside and kept, for the last two of them.

A text with a limit on its rows or with line endings other than `\n` goes the whole way.

Random edits of random texts are compared with laying the result out from nothing, and random widths
with breaking the lines there: words, lines, rows, sizes and the ranges themselves.

### No glyphs in a paragraph (version 1.4)

A paragraph used to copy the glyphs of its words, 16 bytes each, and keep them for as long as it was
mounted. They were read when a row came into sight, once, since the scene keeps what it draws; when
a caret was looked for; and by nothing else. A text of 1 MB took 31.6 MB, and a page of 600
paragraphs 8.6, most of them never seen.

Now a paragraph holds its text and, for each word with the space after it, its length and its width:
8 bytes. That is all that breaking lines needs. A row is a range of bytes that names its first word.
Its glyphs are shaped from the word cache when it is drawn, or when a caret or a point is looked for
in it, into one buffer that the text system keeps. Two things follow from it:

- **Whoever asks where a letter is asks the text system**, not the paragraph, as a word may have
  left the cache and be shaped again.
- **A word of more than 256 bytes is kept in parts**, joined with no break between them. Without it,
  a pasted address or base64 would be shaped whole for each of its rows.

The key of the cache is the word itself up to 16 bytes, in two overlapping numbers, so nothing is
hashed letter by letter or compared after. The advance of a word is kept beside its glyphs, and
measuring reads no glyph.

The one line and the one row of a short text are kept in place, with `smallvec`, which HarfRust
brings anyway: 1,000 rows of two labels are mounted with 4,409 allocations, from 10,409.

## Alternatives Considered

- **cosmic-text's `shape-run-cache` feature.** It caches shaped runs inside the `FontSystem`.
  Every lookup allocates a `String` key and clones the attributes, and the cache has no size
  bound, only an age-based `trim`. With a trim every 4,096 paragraphs it cut the repeated case
  from 9.71 to 7.24 ms, raised the unique case from 10.95 to 11.53 ms and raised the peak
  footprint from 28.5 to 43.2 MB and from 32.8 to 86.4 MB.
- **A cache of whole paragraphs.** It only helps strings repeated exactly, and each entry would
  still hold a cosmic-text buffer.
- **Shaping with HarfRust directly.** It would also replace cosmic-text's font fallback, which
  `ShapeWord` keeps for free. Nothing measured points at `ShapeWord` itself. Chosen later, for text
  that was not laid out here and for the fonts (ADR-0059).
- **Shaping on worker threads.** It shortens the wall time of a large mount and spends more CPU
  in total. Process CPU is one of the numbers compared against native arms.
- **Probing the font before keeping two punctuation marks together.** cosmic-text shapes the pair
  at every break between two ASCII punctuation marks to find ligatures such as `->`. Aratu never
  breaks between them, with no probe.

- **A text laid out in blocks of a few kilobytes**, with only the ones near sight kept. An edit
  would cost the same in any text, but another width would shape all of the text again: 5 ms for 100
  KB, in each frame in which a window is resized. It is also a second kind of layout, with every
  question about carets and rows asked across its blocks. Keeping the widths of the words takes 1.6
  MB for each megabyte of text, serves every text alike, and breaks lines faster than before.
- **The place of each word in the cache, kept in the paragraph**, to draw a row without looking its
  words up. It would save 4 of the 16 µs that a screen of text takes, for half as much memory again.

## Consequences

Creating and clearing 1,000 rows of two labels went from 10.07 to 3.49 ms when the second label
repeats and from 11.00 to 6.54 ms when every word is unique, and the peak footprint of that
process went from 28.4 to 15.3 and from 32.9 to 16.4 MB (ship build, M4).

A character written near the start of a text area, on a MacBook M4 (`--release`,
`time_typing_in_a_long_text`), layout and scene:

| Text | Before version 1.2 | Version 1.2 | Version 1.4 |
| --- | ---: | ---: | ---: |
| 1 KB | 43 µs | 20 µs | 8 µs |
| 10 KB | 384 µs | 26 µs | 7 µs |
| 100 KB | 3,660 µs | 67 µs | 19 µs |
| 1 MB | 48 ms | 0.6 ms | 133 µs |

What is left grows with the text: comparing the two, and moving the words, lines and rows that come
after the edit.

What version 1.4 changed, on the same Mac, `--release`, medians of runs in turns, in `Headless`, a
window of a phone's size with no display:

| | Version 1.3 | Version 1.4 |
| --- | ---: | ---: |
| 600 paragraphs of 300 letters, mounted | 2,137 µs, 8.6 MB | 1,730 µs, 2.2 MB |
| 1,000 rows of two labels, mounted | 878 µs, 3.7 MB | 855 µs, 2.6 MB |
| One text of 1 MB, mounted | 6.1 ms, 31.6 MB | 4.8 ms, 5.5 MB |
| A text of 1 MB, at another width in each frame | 780 µs | 496 µs |
| Forty rows of a phone, drawn | 13.3 µs | 14.4 µs |

A screen of text costs a little more to draw, 27 ns a row, for its words are looked up twice.

Words are shaped apart, so nothing is kerned across a space, and a text has one style: attributes
per run will need a key per style in the cache.

The cache holds at most 4,096 words, each with its key and a boxed glyph slice. Dropping a full
generation frees 2,048 entries in one call.

## Prior Art

- [Blink's Text Stack](https://chromium.googlesource.com/chromium/src/+/HEAD/third_party/blink/renderer/platform/fonts/README.md):
  text cut into words, and a cache of those that were shaped before.
- [`LayoutCache`](https://android.googlesource.com/platform/frameworks/minikin/+/refs/heads/main/include/minikin/LayoutCache.h)
  of minikin: the same in the text of Android.

## References

- [ADR-0007](adr-0007-text-through-a-glyph-atlas.md)
- [ADR-0017](adr-0017-reusing-paragraphs.md)
- [ADR-0059](adr-0059-one-text-engine-over-harfrust.md)
- [Word layout benchmark](../benchmarks/2026-12-20-word-layout.md)
