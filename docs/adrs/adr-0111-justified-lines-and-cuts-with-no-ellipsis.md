# ADR-0111: Justified Lines, and Cuts with No Ellipsis

**Status:** Accepted
**Date:** 2026-12-25
**Version:** 1.0

---

## Context

A text of Aratu could start, be in the middle or end at a side, but not reach both, and one with
more lines than `max_lines` always ended with an ellipsis. The texts of UIKit, of Android and of the
web do both, and an app that is written for one of them expects it.

What a `UILabel` of iOS 27.0 does with a text of 17 points in 220 points of width:

- Each line that wraps is as wide as its room: the spaces share what is left. In Chinese, which has
  none, the ideographs move apart.
- The last line of a paragraph keeps its spaces, also where the app breaks it, and so does one that
  ends with an ellipsis. One that is cut with no ellipsis reaches the side, as the text goes on.
- The label asks for all of its room as soon as it wraps. With lines that start at the left it asks
  for 214 points, the width of its widest line.
- Cut by `byWordWrapping`, the last line ends after a whole word.

Android spreads the spaces alone, and also asks for the whole width.

## Decision

**Two options of a text, off by default.** `justified` has each line that wraps reach both sides,
and `text_align` still places the last line of a paragraph. `without_ellipsis` ends a text that has
more than `max_lines` after the last word that fits. A line breaks at the same word with either.

**The room that is left goes into the advances of the glyphs of the row**, as the row is shaped: of
its spaces, and of the ideographs. A row is shaped each time that something looks at it, so drawing,
carets, touches, selections, links and underlines get the same places with nothing of their own to
work out. What is kept of a text, its words and its rows, is as before, and a new width that breaks
it at the same words moves its letters and lays out nothing.

**The row knows where it starts and how wide it is** once it is shaped. Before, each of those who
read it asked for its left side, by the width that it had with no stretch.

**A text that wraps takes all the width that it is given**, as one of optimal lines does (ADR-0100).
Its box would be as narrow as its widest line otherwise, and that line alone would keep its spaces.

## Alternatives Considered

- **A value of `TextAlign`.** `line_align` and `text_align_vertical` have the same type, where it
  would mean nothing, and it would leave no way to say where the last line of a paragraph is.
- **To look for spaces as the glyphs are placed.** That loop runs for each glyph of each text that
  is drawn, and all would pay for the few that are justified. Carets have a loop of their own, that
  would need the same.
- **To keep the stretch in each row**, worked out as the text wraps. A row holds for a range of
  widths (ADR-0023), and it would change within it.
- **To cut the last line inside a letter**, as `byClipping` does on iOS. Android cuts between words
  there. An app that wants the letter cut can put a text of one line in an element that clips.

## Consequences

Nothing changes for a text that has neither: a row of a list with two texts takes 20,007
instructions to mount on the M4, against 20,045 before, and a frame of a list that scrolls 4,692
against 4,701.

- A justified text whose words are edited has the rows of the paragraph that changed drawn again,
  also those whose words are the same, since a row that was the last may now go on.
- Arabic is stretched at its spaces, not by longer letters (kashida), as in UIKit and in Android.
- A line of few long words has wide gaps, as there is no hyphenation.

The random texts that check that every caret is found again, with words of three scripts and both
directions, now justify half of them.

## Prior Art

- [`text-align: justify`](https://drafts.csswg.org/css-text-3/#valdef-text-align-justify) in CSS:
  lines that fill the box, but for the last one.

## References

- [ADR-0023](adr-0023-text-from-cached-words.md),
  [ADR-0100](adr-0100-letters-and-lines-of-a-text-view.md)
- `crates/aratu-text/src/lines/shaped_row.rs`, `crates/aratu-text/src/tests/justified.rs`,
  `crates/aratu-text/src/tests/cut.rs`
