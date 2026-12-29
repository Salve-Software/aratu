# ADR-0099: Words Put Together from Pairs of Letters

**Status:** Accepted
**Date:** 2026-12-25
**Version:** 1.0

---

## Context

A word that was shown before is found in a cache, with its glyphs and their advances (ADR-0059). A
new one goes through harfrust. In the interface font of Apple that takes 0.7 µs for seven letters on
an M4, and most of it is not about the word: a buffer is filled, properties of each character are
looked up, and each rule of the font is tried on each glyph.

The names, prices and dates of a real list are all new words. Three new texts in each of 1,000 rows
took 18.2 ms to build, lay out and show, and 13 ms of them were spent in harfrust.

## Decision

**A word is put together from the advance of each letter and the kerning of each pair, when nothing
else in its font can touch it.** Its glyphs and advances are those that harfrust gives, bit by bit.

**The font is asked which letters are free of its other rules.** A small reader of `GSUB` and `GPOS`
tells whether a rule could do something in a text made of a set of glyphs. It is asked about letters
and digits at once, then about signs, accents, Greek and Cyrillic as words with them come. If some
rule could do something, the set is halved until the letters that it is about are alone, and those
are left out. San Francisco leaves out the colon, which it raises between digits. What the reader
cannot tell counts as a rule that could.

**A ligature leaves out a pair, not a letter.** Its rule needs its first two letters next to each
other, so a word with `fi` in Roboto is shaped by harfrust, and one with `fa` is not.

**The kerning is learned from words that harfrust shaped**, by size, weight and script. We read no
kerning. A word with a pair that no word had before is shaped whole, and tells of all of its pairs.
What is known is kept in 2,048 slots, where the pairs of the first 45 letters that a font shows
never share one.

**A font is asked after 50 words**, which take longer to shape than it takes to ask. A small first
screen pays nothing.

**All else goes on as before:** words from right to left, marks, emoji, and fonts with `morx`,
`kerx` or `kern`, whose rules are not about sets of glyphs. If a word comes back from harfrust with
other glyphs than its letters say, that font goes back to harfrust for good.

## Alternatives Considered

- **A larger cache of words.** It does nothing for those that are new, and takes memory for good.
- **To read the kerning from the font.** It has pairs, classes, several rules in a row, and values
  that change with the weight and the size. We would have a second harfrust.
- **`closure_lookups` of read-fonts**, which tells the same of a set of glyphs. It made an app
  130 KB larger, and ours takes 29. In 398 fonts and 22,500 sets ours never missed a rule that the
  other found.
- **The flags of harfrust that tell where a shaped text may be cut.** They tell that two parts can
  be shaped apart, and a kerned pair is just where they cannot.
- **To shape a line at once.** What harfrust does once per call is shared by more words, but no word
  is found in a cache.

## Consequences

MacBook M4, `--release`, San Francisco:

| | Before | Now |
| --- | ---: | ---: |
| A new word of seven letters | 758 ns | 131 ns |
| One that is in the cache | 94 ns | 94 ns |
| 1,000 rows with three new texts each, shown | 18.2 ms | 4.75 ms |

- The glyphs and advances are the same as those of harfrust in 1,578 cuts of 399 font files of macOS
  26 and Android 17, with random words in Latin, Greek and Cyrillic, words of a dictionary, and
  signs that fonts have rules for. `fonts/plain/tests.rs` does a part of it.
- To ask a font takes 13 µs for San Francisco and 21 for Roboto.
- A size and weight of a font with new words takes 9 KB more.
- Times as 12:30 in San Francisco, digits of the same width, and ligatures are shaped as before.

## Prior Art

- [`GSUB`](https://learn.microsoft.com/en-us/typography/opentype/spec/gsub) and
  [`GPOS`](https://learn.microsoft.com/en-us/typography/opentype/spec/gpos), in the specification of
  OpenType: the rules that a letter has to be free of.

## References

- [ADR-0059](adr-0059-one-text-engine-over-harfrust.md),
  [ADR-0063](adr-0063-parts-of-a-text-set-apart.md)
- `crates/aratu-text/src/fonts/layout.rs`, `crates/aratu-text/src/fonts/rules.rs`,
  `crates/aratu-text/src/fonts/plain.rs`
