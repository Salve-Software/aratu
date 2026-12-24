# A long text against AppKit, on macOS

**Date:** 2026-12-21.

`examples/article`: 200 paragraphs of four to nine sentences, some 100 KB, in a window of a phone's
size. It is read, scrolled by 12 points a frame, or written in, a character a frame before its first
line. The same words, sizes and colors on both sides:

- `aratu --whole` and `aratu --edit`: one text, and a text area.
- `aratu`: a text for each paragraph and each title, 225 of them.
- `NSTextView` on TextKit 2, with all of the text, in an `NSScrollView`
  (`bench/macos/appkit-article`).
- Labels: an `NSTextField` for each paragraph and title, laid out by hand.

## Conditions

- **machine:** MacBook M4, macOS 26.6.2, 120 Hz, AC power
- **builds:** `cargo build --release`; `swiftc -O`, Swift 6.4
- **commands:** `article --auto --json --frames 600` and `appkit-article --frames 600`, with
  `--whole`, `--labels` or `--edit`, under `/usr/bin/time -l`; interleaved, medians with the range
- **`python3 bench/run.py --suite article`** and **`--suite draft`** run the same. The table of
  2,000 paragraphs is from one that was cut short.

## Results

### Read, 200 paragraphs, five runs

| Measure | aratu, one text | `NSTextView` | aratu, a text each | labels |
| --- | ---: | ---: | ---: | ---: |
| Main thread per frame, median, µs | 105 (97 to 111) | 1,983 (1,079 to 2,144) | 110 (92 to 121) | 3,083 (3,054 to 3,148) |
| 99th percentile, µs | 622 (545 to 669) | 3,452 (1,916 to 3,806) | 736 (707 to 826) | 4,313 (4,037 to 4,730) |
| Longest frame, ms | 0.9 (0.7 to 1.3) | 17.9 (15.7 to 48.8) | 1.3 (1.0 to 1.4) | 16.0 (5.4 to 23.2) |
| Process CPU of the run, ms | 290 (280 to 300) | 1,500 (900 to 1,550) | 300 (290 to 320) | 1,950 (1,920 to 1,980) |
| Peak memory, MB | 30 (30 to 31) | 95 (94 to 96) | 31 (31 to 32) | 90 (89 to 90) |

### Read, 2,000 paragraphs, three runs

| Measure | aratu, one text | `NSTextView` | aratu, a text each | labels |
| --- | ---: | ---: | ---: | ---: |
| Frames a second | 119 | 120 | 119 | 59 |
| Process CPU of the run, s | 0.34 (0.31 to 0.35) | 1.35 (1.18 to 1.41) | 0.40 (0.31 to 0.54) | 18.6 (13.6 to 21.6) |

### Written, a character a frame, 400 frames, three runs

| Paragraphs | Measure | aratu | `NSTextView` |
| ---: | --- | ---: | ---: |
| 20 | Main thread per frame, median, µs | 149 (137 to 155) | 976 (911 to 1,188) |
| | 99th percentile, µs | 814 (535 to 875) | 3,240 (2,689 to 5,853) |
| | Peak memory, MB | 27 | 26 |
| 200 | Main thread per frame, median, µs | 243 (226 to 298) | 1,205 (1,113 to 1,230) |
| | 99th percentile, µs | 982 (959 to 1,027) | 2,688 (2,528 to 3,266) |
| | Peak memory, MB | 30 | 25 |
| 2,000 | Main thread per frame, median, µs | 1,252 (1,117 to 1,438) | 1,220 (1,073 to 1,496) |
| | 99th percentile, µs | 3,222 (2,877 to 4,537) | 3,383 (3,372 to 3,526) |
| | Peak memory, MB | 66 (61 to 66) | 26 (26 to 29) |

## Reading them

Both show only what is near sight. AppKit draws it with Core Graphics on the main thread as it
comes, and Core Animation copies what was there from one backing store to the next. Aratu puts each
line together once and moves it with the compositor (ADR-0035), so a frame in which no line comes
does next to nothing (ADR-0040).

The memory of the AppKit arms, read, went up between runs. In the first three after the build they
peaked at 24 to 28 MB. In every one since, Core Animation made those copies with Metal in the app's
process, and they took 90 to 96. What changes its mind was not found.

Written in, `NSTextView` costs the same in any text, as it lays out what it shows and guesses the
height of the rest. Aratu lays out all of the text, and then again only the line that was edited.
What it moves in memory to make room for a character grows with what comes after it (ADR-0023): five
to six times less work than AppKit up to 100 KB, the same with a megabyte, and by then 40 MB more.

## 2026-12-24: what was wrong, and what changed

**The rival drew nothing in the runs above where it was written in.** `NSTextView` stood scrolled
away from the line it was given, so those are the costs of AppKit's layout alone.
`bench/macos/appkit-article` now goes back to that line after each character, as Aratu does.

A paragraph of Aratu no longer holds its glyphs (ADR-0023, version 1.4), and what moves in memory
for a character is 8 bytes for each word after it. Three runs of 400 frames, before that, after it,
and AppKit, all of it shown:

| Paragraphs | Measure | Before | After | `NSTextView` |
| ---: | --- | ---: | ---: | ---: |
| 20 | Main thread per frame, median, µs | 416 | 397 | 3,268 |
| | Peak memory, MB | 27.8 | 27.6 | 104.7 |
| 200 | Main thread per frame, median, µs | 639 | 440 | 2,946 |
| | Peak memory, MB | 31.8 | 28.2 | 104.1 |
| 2,000 | Main thread per frame, median, µs | 2,341 | 816 | 2,933 |
| | Peak memory, MB | 57.5 | 38.1 | 107.2 |

All the suites as of this day are in [another page](2026-12-24-macos-suites.md).
