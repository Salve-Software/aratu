# ADR-0093: Rows as Tall as Their Font

**Status:** Accepted
**Date:** 2026-12-24
**Version:** 1.2

---

## Context

A text with no `line_height` had rows of 1.25 times its size, rounded to a point, on every system.
No system does that. The rows of a `UILabel` are as tall as the ascent and the descent of its font,
which for San Francisco is 1.1934 times the size, and those of a `TextView` or a Compose `Text` are
the same two in whole pixels: 37 pixels for Roboto at 12 points on a phone of 2.625 pixels a point,
where Aratu had 39.4. A card with four texts was 10 pixels taller than the one of the system, and
everything under it was lower.

The baseline of each row also came from the fonts of the letters in it, so that a letter of a taller
font, as an emoji, moved the others.

## Decision

**A text with no `line_height` takes the height of its rows from its font**, for its size, weight
and design, whether the font is the system's or comes with the app. The gap that a font asks for
between rows is left out, as UIKit and Android do.

**Each system rounds in its own way.** `Platform::has_whole_pixel_rows` tells which:

- On Apple a row has the exact height, and the whole text is rounded up to a pixel by the layout.
  Only the font that the text asks for counts, and not those that fill in for letters it lacks.
- On Android, Linux and Windows the part above the baseline and the one below it are each rounded to
  a pixel. There is room for all the fonts that the text uses, as those of Arabic or Thai are much
  taller than Roboto. A `line_height` that the app writes is rounded up to a pixel, as Compose does.

**All rows of a text are as tall, and their letters stand at the same place in them.** Both come
from the fonts asked for and not from the letters of the row, so that a row does not move as it is
typed in.

**The room that a `line_height` adds is around the letters**, as on Android and on the web. UIKit
puts it all above them, and so does `line_align(TextAlign::End)`. In an element that is taller than
its rows they start at the top, as in a `TextView`. `text_align_vertical` puts them in the middle,
as in a `UILabel`, or at the end.

**Each row is at its nearest pixel, and stays there as others come after it.** A `UILabel` counts
from the bottom: its last row goes to the nearest pixel, and those above are whole pixels from it.
`snap_lines_to_last` asks for that, for a screen that has to have the pixels of one in UIKit.

`display_scale()` tells an app how many pixels a point has, for what it wants to round by itself.

## Alternatives Considered

- **An option for it, with 1.25 as before.** Every text of every app would have to ask to look like
  the others on the phone.
- **The same height on all systems**, which makes a screen the same everywhere. Nobody compares the
  phones side by side, and everybody compares an app with the others on theirs.
- **A height for each row.** A `TextView` makes only the row with the Japanese word taller. The row
  at a point, and those in sight of a text of 100,000 rows, would have to be searched for in a table
  and not divided for.
- **To ask the system**, with `CTFontGetAscent` or `Paint.getFontMetricsInt`. The tables of the font
  say the same, and need no call for each style.
- **To count from the last row in every text**, as `UILabel` does. The rows of a text that grows, as
  an answer that arrives in parts, would move by a pixel and back, and all of them would be drawn
  again.

## Consequences

- The heights are the same as the system's: 550 of 550 on iOS 27, for San Francisco, its semibold
  and its three other designs from 10 to 34 points, with one to ten rows, and 165 of 165 on Android
  17, for Roboto, two of its weights, the serif and the monospaced font, with one, two and five
  rows. The baseline of a single row is in the same pixel as that of a `UILabel` in 33 of 33 sizes
  and faces, and those of several rows are up to one pixel away. With `snap_lines_to_last` all rows
  are in the same pixels in 679 of 710 texts, of one to five rows in boxes up to 2 points taller,
  where they are in 467 without it. In the other 31 there is half a pixel to round, and it goes the
  other way.
- The same text is not as tall on each system, and not in the simulator of a phone and on the Mac,
  whose San Francisco is 1.1777 times the size. A test that wants a number writes the `line_height`.
- On Android a paragraph with one word in Japanese has all of its rows taller. In other scripts a
  row may be a pixel taller than that of a `TextView`, which measures those letters at a size
  without the fraction. For Arabic and Thai the NDK gives the compact fonts, whatever is asked for,
  and a `TextView` of Android 17 uses the tall ones.
- Building, showing and removing 1,000 rows with 3,000 texts takes 2.51 ms, as before (M4,
  `--release`): what most texts do not have became smaller, and a label went from 496 to 448 bytes.
- The first baseline of a text is known without shaping its first row.

## Prior Art

- [`line-height`](https://drafts.csswg.org/css-inline-3/#line-height-property) in CSS: what a line
  has beyond its font is half above the letters and half under them.

## References

- [ADR-0051](adr-0051-text-as-large-as-the-user-asks.md),
  [ADR-0059](adr-0059-one-text-engine-over-harfrust.md),
  [ADR-0063](adr-0063-parts-of-a-text-set-apart.md)
- `crates/aratu-text/src/row_box.rs`, `crates/aratu-text/src/tests/rows.rs`,
  `crates/aratu-ui/src/host/labels.rs`, `crates/aratu-android/examples/in_app/main.rs`
