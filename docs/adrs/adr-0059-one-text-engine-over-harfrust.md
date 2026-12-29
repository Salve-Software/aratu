# ADR-0059: One text engine, over HarfRust

**Status:** Accepted
**Date:** 2026-12-22
**Version:** 1.5

---

## Context

Text that runs left to right was already laid out from cached words (ADR-0023), and the interface
font of Apple systems shaped and drawn here (ADR-0038). cosmic-text still did three things: shape
what the interface font lacks, lay out any text with a right-to-left run or a tab, and keep the
database of fonts. It cost more than it did:

- Its last version, 0.19.0, takes HarfRust 0.5.2 and `read-fonts` 0.37. The color glyphs and the
  outlines used `skrifa` 0.50, with `read-fonts` 0.47. An app had both copies.
- A label in Hebrew took 16 µs to give another number, and one in Latin 0.7: nothing it laid out
  was cached, and every width broke the lines again from the start.
- Its fallback chose a font by family, and set none of what the system sets in it. On Apple systems
  a word in Arabic was 4 to 10% too wide, one in Georgian 9% too narrow, and an emoji in text of 13
  points a third too small.
- Chinese was not drawn at all on macOS 26 and iOS 27. The system's font for it, PingFang UI, keeps
  its outlines in a table of Apple's own, `hvgl`, that no library reads.

## Decision

**Every text is made of cached words** (`lines.rs`). A line with a letter that runs right to left is
analyzed by `unicode-bidi`, and its words are shaped one by one in their direction. The glyphs of a
paragraph stay in the order of the text, whichever way they run. The ones at a level other than 0
are kept aside, as ranges, so a text that runs one way pays for one look at its bytes. A row is put
in the order it is seen in only when it is placed, or asked about a caret or a selection.

**Fonts are files, opened here** (`fonts.rs`). A font is mapped once. A style takes a *cut* of it, at
a weight and an optical size, and glyphs are known by their cut. HarfRust 0.16 shapes, and the font
model of `read-fonts`, which it is made on, has the character map, metrics, outlines and color glyphs.
Mapping a file is the one `unsafe` call, in a crate for it (`aratu-fonts`).

**The platform names the font, and is asked for what the font does not tell.** `Platform` is nine
functions, each of which a system may not have:

- `find_fallback` names the fonts for a text in a weight, a slant and a size: the file, which of its
  fonts by index or PostScript name, and where along its axes. Core Text and `AFontMatcher` answer it.
- `outline` tells the outline of a glyph, for a font that has none we read. Core Text does.
- `paint` draws a color glyph, for the format of iOS.
- `emoji_metrics` tells how large its emoji are in text of a size, and how far under the baseline.
- `find_design` names the system's font of a design, monospaced, serif or rounded, as
  `find_fallback` does.
- `weight_axis` tells where along its axis the interface font has a weight: San Francisco has
  "medium" at 510, "semibold" at 590 and "heavy" at 860.
- `installed_fonts` lists the font files, for systems with no such answers. Linux and Windows look
  through them for the font with the most of what is missing, nearest in weight.
- `line_breaks` tells where a line may break in a language written without spaces between words, and
  `word_breaks` where its words begin and end.

**The dictionaries are the system's** (version 1.4). Unicode leaves it to a dictionary where a line
breaks in Thai, Lao, Burmese and Khmer. Only a line with such letters is asked about, once, when it
is laid out, and only the breaks between two such letters are taken. Each word then comes from the
cache like any other. `CFStringTokenizer` answers on Apple systems, and on Android the system's ICU,
which the NDK has since Android 12. Its Java class answers on Android 11.

A word that is selected or crossed in a field is one of the dictionary too, in these languages,
Chinese and Japanese. By Unicode's rules alone each letter would be one. Only the letters around it,
up to a space or a sign, are asked about: macOS takes 4 µs a letter in Thai and 10 in Chinese.
Android answers in Java, as nobody waits for one word.

**Fonts an app brings come before the interface font.** A `FontFamily` is the bytes of its files,
which `include_bytes!` has at build time. An app names one for all its texts (`Config::font`) or for
one of them (`Element::font`). They are opened when the first text asks for them. The face nearest in
slant, width and weight is cut as any other, along its axes if it varies. What it lacks goes to the
interface font and then to the ones the platform names.

**The system's other fonts are families too**: `FontFamily::MONOSPACED`, `SERIF` and `ROUNDED`. They
are asked for by what they are, as each system has others: SF Mono, New York and SF Rounded on Apple's,
Droid Sans Mono and Noto Serif on Android 17, which has none with round ends. Where a system has none
of a design, the text is in the interface font. Core Text keeps to itself the files of SF Mono and SF
Rounded. The font of Core Graphics under each tells it.

**A bold that a font does not have is made**, as a slant is. Droid Sans Mono has one weight, and so do
many fonts of apps. Asked for 600 or more, a font at least 200 lighter that has none so heavy gets a
line around its outlines, a 34th of an em wide. Its left edge, its baseline and its advances stay.
That is what Android 17 does, measured on its bitmaps; it is the web's rule for when. A font that Core
Text named is left as it is.

**A font that only Core Text can read is kept as it found it** (version 1.5). To open one from its
file, Core Text makes each font that is in there, and PingFang has all of its cuts and weights in one:
7 ms for each weight. The one that it answered with is put to the size of the outlines by its font of
Core Graphics, with its own axes. Asked for another size in any other way, Core Text chooses the cut
for that size instead.

A word goes to the first font of its style with all of each letter. A letter followed by U+FE0F goes
to the first one that has it in color. What no font has is remembered, and not looked for again.

**Core Text's habits are followed**, as the ones read from its answers: each font's own tracks
(`trak`), the text and the display cut of PingFang to either side of 20 points, and Apple's emoji,
which below 24 points are drawn up to a quarter larger, lower, and on whole points. iOS has them a
fortieth of the size lower than macOS. Italics are San Francisco's own, no longer the upright leaned.

## Alternatives Considered

- **A newer cosmic-text.** There is none. Moving it to HarfRust 0.16 means its font cache, shaping
  and layout, for a layout that would still not be cached.
- **Core Text on Apple systems for all text.** Exact by definition. It would be a second engine with
  its own line breaking and metrics, and a slower one: making a line of a new label takes it 5 µs in
  Latin, 39 in Arabic and 72 to 83 in Hebrew (macOS 26.6.2, M4), where the table below has 0.4 to 1.5.
- **parley with fontique.** It lays out rich text, with styles by range, and shapes a paragraph
  whole. Words would not be shared between labels, which is where the time is (ADR-0023).
- **`fontdb` for the files.** It reads the names of every font it loads, and its choice by family is
  what the platforms answer better.
- **Reading `hvgl`.** The format is described nowhere but in Apple's code.
- **Families registered under a name, and asked for by it.** A name that nobody registered fails when
  a text shows. A `static` that is not there does not compile, and two are compared by address.
- **The system's other fonts by their files or their names.** Core Text answers a name that begins
  with a dot with Times New Roman, and says so in the log. The files have other names on macOS than on
  iOS, where two folders have them, and are Apple's to move.
- **Leaving a text that asks for bold as light as its font.** iOS does. A name in bold among others
  would then say nothing on Android, in the only monospaced font it has.
- **Asking the platform to draw such glyphs instead of telling their outlines.** It would leave two
  rasterizers with other edges side by side in a line.
- **Android's dictionaries through Java alone.** One way for every version, but a label of one word
  takes 11 µs on the emulator, where the native library takes 0.45.
- **Dictionaries of our own**, as ICU4X has. Each app would carry what every phone already has.

## Consequences

The glyphs, sizes and texels of 198 lines of English, Greek, Russian and signs, in six sizes, three
weights and five widths, 17,820 layouts, are the same as before, byte by byte.

The width of any text is now the one Core Text gives, to 0.2%, on macOS 26.6.2 and in the iOS 27.0
simulator. Latin is held to that in nine weights, upright and italic, at eleven sizes, and 13 strings
of other scripts in three weights at nine sizes (`crates/aratu-metal/tests/text.rs`). Capitals are up
to 0.8% wider in the thinnest weights, for the font kerns some with the space beside them, and words
are shaped apart. A Latin text in Georgia, Helvetica Neue or Avenir Next, brought as an app would, is
held to the same 0.2% on macOS, and one in SF Mono, New York and SF Rounded on both. How far off the
13 were on macOS, at 13, 17 and 32 points, regular and bold:

| | Before | After |
| --- | ---: | ---: |
| 漢字 | −15.3 to +9.0% | 0.00% |
| かなカナ | −11.5 to −0.6% | 0.00% |
| 한국어 텍스트 | −2.8 to +1.4% | 0.00% |
| مرحبا بالعالم | +3.3 to +10.5% | up to 0.02% |
| שלום עולם | 0 to +4.5% | up to 0.04% |
| हिन्दी में | −2.7 to +9.6% | up to 0.14% |
| ภาษาไทย | −4.4 to +2.2% | 0.00% |
| ქართული | −8.7 to 0% | up to 0.03% |
| ❤️ | −32.0 to −10.0% | 0.00% |

The first Chinese letter in a weight takes 2 to 3 ms of the frame that shows it, where it took 8 to 9
before version 1.5 (macOS 26.6.2, M4).

MacBook M4, `--release`, before (9c98d35) and after (1d86dc9), in µs but where it says:

| | Before | After |
| --- | ---: | ---: |
| A Latin label of five words given another number, laid out and placed | 0.66 | 0.43 |
| The same in Hebrew | 16.1 | 1.5 |
| In Arabic | 22.4 | 1.4 |
| English and Hebrew in one line | 10.3 | 1.0 |
| 60,000 labels with two new words each, ms | 288 to 305 | 138 to 141 |
| The text system and its first label, ms | 2.2 | 0.25 |

Without a window, creating and clearing 1,000 rows of words not seen before takes 43% fewer cycles,
and scrolling a list with a number in each row 19% (ship build).

The library of `examples/mail` went from 2,867,104 to 2,692,536 bytes, and `aratu-text` has 25 crates
of others under it, where it had 43. HarfRust 0.16 is 55 KB more than 0.5.

There is a layout engine to keep here that others kept: the rules of bidirectional text, and carets
in it. 400 random texts of Latin, Hebrew, Arabic and Han check that a point finds the caret it came
from.

An analysis for each line that runs both ways is made anew on every change of it. A long text with a
right-to-left letter anywhere asks for carets the longer way in all of its rows.

A label of one Thai word takes 0.48 µs with the dictionary and 0.15 without, and a line of 110 letters
6.6 µs and 2.0 (MacBook M4, `--release`). Lines in Chinese, Arabic and Hindi take as long as before.
On Linux and Windows, which have no dictionary, such a text breaks only at its spaces.

A letter spacing is added inside joined Arabic letters too.

`outline` and `paint` open the font from its file. A name in a file with 268 instances takes Core
Text 3 ms, once.

HarfRust 0.16 spreads the glyphs of a font with a `trak` and a `STAT` table for a text of 12 points,
with no way to ask it not to. Such a font is shown to it without its `trak` table.

## Prior Art

- [UAX #9](https://www.unicode.org/reports/tr9/), the Unicode bidirectional algorithm, and
  [UAX #14](https://www.unicode.org/reports/tr14/), line breaking.
- [HarfRust](https://github.com/harfbuzz/harfrust), the port of HarfBuzz, and
  [Fontations](https://github.com/googlefonts/fontations), which has `read-fonts`.
- [COSMIC Text](https://github.com/pop-os/cosmic-text), which laid out text here before, with
  [swash](https://github.com/dfrg/swash).

## References

- [ADR-0023](adr-0023-text-from-cached-words.md),
  [ADR-0029](adr-0029-color-glyphs-as-pictures-and-the-platforms-fallback.md),
  [ADR-0038](adr-0038-the-interface-font-at-its-size.md),
  [ADR-0058](adr-0058-glyphs-drawn-by-a-rasterizer-of-our-own.md)
- `crates/aratu-text/src/fonts.rs`, `crates/aratu-text/src/lines.rs`, `crates/aratu-text/src/breaks.rs`,
  `crates/aratu-fonts/src/lib.rs`, `crates/aratu-metal/src/fonts.rs`, `crates/aratu-android/src/breaks.rs`
