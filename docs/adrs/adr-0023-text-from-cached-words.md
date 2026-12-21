# ADR-0023: Lay out left-to-right text from cached words

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.2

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

Text with no right-to-left run, tab, bidi control or separator inside a line is laid out by
`aratu-text` itself (`lines.rs`):

- The text is split at line endings as cosmic-text's `LineIter` does, and each line into words at
  the break opportunities of `unicode-linebreak`, with each white space character a word of its own.
- A word is shaped by cosmic-text's `ShapeWord` with the default attributes and kept in a
  cache keyed by its text (`words.rs`). A glyph is 16 bytes: glyph id, face index, and advance and
  offsets in ems, so one entry serves every font size.
- The cache has two generations of up to 2,048 words. A word found in the older one moves to
  the younger; when the younger is full it becomes the older and the previous older one is
  dropped. Loading every system font clears the cache.
- A paragraph copies its words' glyphs. Lines are broken greedily with the same additions and
  comparisons as cosmic-text's `layout_to_buffer`: word by word, glyph by glyph for a word wider
  than the line, and the white space before a break left out of both lines. Baselines, subpixel
  bins and raster keys are computed as cosmic-text computes them.
- A width that every unwrapped line fits in keeps the unwrapped lines.

### Styles (version 1.1)

A cache key is one private-use character for the font style, then the word: the same word in
regular and bold is two entries. A weight sets the `wght` axis of the system font, which is
variable; a face with no italic is skewed by cosmic-text. Lines are aligned across the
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

A text with a limit on its rows, with line endings other than `\n` or with anything that
cosmic-text lays out goes the whole way.

Any other text goes through a cosmic-text `Buffer` as before. Its paragraphs are also laid out
once without a limit and keep that layout at any width that fits their left-to-right lines.

A test lays out 17 texts, with line endings, CJK, emoji, accents and words wider than the line,
at nine widths and two sizes both ways, and requires the same extent, glyph rectangles and atlas
regions.

Random edits of random texts are compared with laying the result out from nothing, and random widths
with breaking the lines there: words, lines, rows, sizes and the ranges themselves.

## Alternatives Considered

- **cosmic-text's `shape-run-cache` feature.** It caches shaped runs inside the `FontSystem`.
  Every lookup allocates a `String` key and clones the attributes, and the cache has no size
  bound, only an age-based `trim`. With a trim every 4,096 paragraphs it cut the repeated case
  from 9.71 to 7.24 ms, raised the unique case from 10.95 to 11.53 ms and raised the peak
  footprint from 28.5 to 43.2 MB and from 32.8 to 86.4 MB.
- **A cache of whole paragraphs.** It only helps strings repeated exactly, and each entry would
  still hold a cosmic-text buffer.
- **Shaping with harfrust directly.** It would also replace cosmic-text's font fallback, which
  `ShapeWord` keeps for free. Nothing measured points at `ShapeWord` itself.
- **Shaping on worker threads.** It shortens the wall time of a large mount and spends more CPU
  in total. Process CPU is one of the numbers compared against native arms.
- **Probing the font before keeping two punctuation marks together.** cosmic-text shapes the pair
  at every break between two ASCII punctuation marks to find ligatures such as `->`. Aratu never
  breaks between them, with no probe.

- **A text laid out in blocks of a few kilobytes**, with only the ones near sight kept. An edit
  would cost the same in any text, and a megabyte would not take 20 to hold. It is a second kind of
  layout with every question about carets and rows asked across its blocks, for texts that few
  screens have. To be done when one does.

## Consequences

Creating and clearing 1,000 rows of two labels went from 10.07 to 3.49 ms when the second label
repeats and from 11.00 to 6.54 ms when every word is unique, and the peak footprint of that
process went from 28.4 to 15.3 and from 32.9 to 16.4 MB (ship build, M4).

A character written near the start of a text area, on a MacBook M4 (`--release`,
`time_typing_in_a_long_text`), layout and scene:

| Text | Before version 1.2 | Now |
| --- | ---: | ---: |
| 1 KB | 43 µs | 20 µs |
| 10 KB | 384 µs | 26 µs |
| 100 KB | 3,660 µs | 67 µs |
| 1 MB | 48 ms | 0.6 ms |

What is left grows with the text: comparing the two, and moving the glyphs and words that come after
the edit, 16 bytes each.

There are two layout paths. Text gains or loses a right-to-left character and changes path,
and a feature has to be built in both or the fast path has to send such text to cosmic-text.
The fast path covers only what labels use today: one font size, the default family and weight,
left alignment and no ellipsis. Attributes per run will need a key per style in the cache.

The two paths differ where the fast one keeps two punctuation marks in one word: cosmic-text
breaks there unless the font forms a ligature, and it shapes the marks apart, without kerning
between them. A word that shapes to no glyph makes no line of its own in the fast path. With no
width, cosmic-text aligns each line of the text across its own widest line, and its line limit
counts the lines of each line of the text separately; the fast path does both for the whole
paragraph. The comparison test covers weights and alignment only at a given width, and not
ellipses.

The cache holds at most 4,096 words, each with its key and a boxed glyph slice. Dropping a full
generation frees 2,048 entries in one call. Shaping still depends on cosmic-text's `ShapeWord`
and on its glyph fields being public.

## References

- [ADR-0007](adr-0007-text-through-a-glyph-atlas.md)
- [ADR-0017](adr-0017-reusing-paragraphs.md)
- [Word layout benchmark](../benchmarks/2026-12-20-word-layout.md)
- Android's `LayoutCache` and Blink's word shape cache, which cache shaping per word
