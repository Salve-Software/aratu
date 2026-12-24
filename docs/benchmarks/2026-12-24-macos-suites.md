# Every suite against AppKit, on macOS

**Date:** 2026-12-24. **Raw data:** `bench/results/2026-12-24-*`.

All the suites of `bench/run.py` on one night, after the refactoring of 2026-12-22, whole pixels in
layout (ADR-0080) and texts that keep no glyphs (ADR-0023, version 1.4). What each shows is in its
own page: [rects](2026-12-20-macos-rects.md), [tiles](2026-12-19-macos-tiles.md),
[spin](2026-12-20-macos-spin.md), [list](2026-12-20-macos-list.md), [feed](2026-12-20-macos-feed.md)
and [long texts](2026-12-21-macos-long-text.md).

## Conditions

- **machine:** MacBook M4 (`Mac16,1`), macOS 26.6.2, display at 120 Hz, AC power, with nobody at it
- **commit:** `2bdc5ad`, built with `--features aratu-shell/wgpu` as `bench/run.py` does
- **toolchains:** rustc 1.95.0; Swift 6.4, `-O`
- **runs:** 600 frames each, three times for the texts and twice for the rest, in forward and
  reverse order after one warm-up run; medians
- **a dialog of the system** was open over the window in all of the runs, of both sides

## Results

Aratu / AppKit in each cell, and in bold where AppKit is ahead. `NSTextView` is the rival of one
text, a field for each paragraph that of a text each, `NSTableView` that of lists, and a `CALayer`
for each box or tile that of the rest.

| | Main thread, median, µs | 99th percentile, µs | Processor, s | WindowServer, s | Peak memory, MB | First frame, ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Read, 200 paragraphs, one text, scrolled | 127 / 2,748 | 650 / 3,810 | 0.25 / 1.78 | 1.93 / 2.50 | 26 / 95 | 90 / 125 |
| Read, 2,000 paragraphs, one text, scrolled | 138 / 2,851 | 706 / 4,082 | 0.28 / 1.82 | 2.45 / 2.51 | 30 / 99 | 90 / 129 |
| Read, 200 paragraphs, one text, flung | 175 / 3,122 | 793 / 4,718 | 0.38 / 2.06 | 2.45 / 2.50 | 26 / 99 | 100 / 124 |
| Read, 2,000 paragraphs, one text, flung | 171 / 2,988 | 1,566 / 4,700 | 0.37 / 1.88 | 2.48 / 2.49 | 30 / 102 | 90 / 128 |
| Read, 200 paragraphs, a text each, scrolled | 134 / 3,181 | 702 / 3,902 | 0.26 / 2.05 | 1.90 / 2.52 | 27 / 91 | 89 / 142 |
| Read, 2,000 paragraphs, a text each, scrolled | 110 / 14,907 | 511 / 15,659 | 0.26 / 16.96 | 2.19 / 4.10 | 34 / 129 | 97 / 330 |
| Read, 200 paragraphs, a text each, flung | 184 / 3,266 | 916 / 3,852 | 0.39 / 2.08 | 2.44 / 2.45 | 28 / 91 | 90 / 143 |
| Read, 2,000 paragraphs, a text each, flung | 174 / 15,129 | 1,755 / 16,092 | 0.41 / 12.71 | 2.47 / 3.01 | 35 / 131 | 94 / 331 |
| Written, 20 paragraphs | 373 / 3,321 | 1,264 / 3,713 | 0.42 / 2.31 | 2.34 / 2.52 | 25 / 103 | 93 / 145 |
| Written, 200 paragraphs | 431 / 2,933 | 1,529 / 5,109 | 0.46 / 2.04 | 2.41 / 2.55 | 26 / 105 | 100 / 146 |
| Written, 2,000 paragraphs | 849 / 2,924 | 3,075 / 5,053 | 0.71 / 2.03 | 2.40 / 2.55 | 36 / 108 | 107 / 137 |
| List, 1,000 rows, scrolled | 106 / 1,516 | 470 / 2,324 | 0.24 / 1.08 | 1.93 / 2.25 | **19 / 18** | 89 / 124 |
| List, 100,000 rows, scrolled | 106 / 1,541 | 463 / 2,400 | 0.24 / 1.11 | 1.57 / 2.33 | 19 / 19 | 95 / 125 |
| List, 1,000 rows, flung | 222 / 2,080 | 459 / 2,990 | 0.29 / 1.41 | 1.63 / 2.43 | **20 / 19** | 86 / 122 |
| List, 100,000 rows, flung | 239 / 2,266 | 520 / 3,458 | 0.30 / 1.47 | 1.78 / 2.57 | **20 / 19** | 91 / 118 |
| Feed, 1,000 posts, scrolled | 132 / 2,109 | 751 / 3,522 | 0.26 / 1.38 | 2.18 / 2.52 | **23 / 20** | 88 / 127 |
| Feed, 100,000 posts, scrolled | 136 / 2,096 | 697 / 3,558 | 0.26 / 1.34 | 2.39 / 2.51 | **23 / 20** | 94 / 127 |
| Feed, 1,000 posts, flung | 400 / 2,663 | 1,783 / 4,297 | 0.38 / 1.75 | 2.25 / 2.47 | **24 / 21** | 95 / 127 |
| Feed, 100,000 posts, flung | 374 / 2,701 | 1,702 / 4,432 | 0.38 / 1.73 | 2.27 / 2.56 | **24 / 21** | 91 / 130 |
| 180 tiles, 8 flipped a frame | 314 / 532 | **794 / 714** | 0.34 / 0.41 | **2.48 / 2.46** | **18 / 17** | 88 / 111 |
| 1,800 tiles, 8 flipped a frame | 374 / 712 | 1,172 / 1,345 | 0.38 / 0.56 | **2.39 / 2.38** | **21 / 18** | 91 / 119 |
| 180 tiles, all turning | **635 / 454** | **759 / 696** | **0.53 / 0.42** | 2.48 / 2.50 | **19 / 17** | 90 / 119 |
| 1,800 tiles, all turning | 1,693 / 2,059 | 1,925 / 2,438 | 1.28 / 1.32 | 2.19 / 3.08 | **107 / 20** | 97 / 126 |
| 1,000 boxes, panned | 83 / 224 | 165 / 384 | 0.20 / 0.27 | 2.01 / 2.26 | **18 / 17** | 92 / 122 |
| 10,000 boxes, panned | 118 / 1,629 | 172 / 2,062 | 0.39 / 1.13 | 2.30 / 2.99 | **125 / 27** | 90 / 146 |
| 100,000 boxes, panned | 114 / 6,160 | 184 / 7,866 | 0.39 / 4.40 | 2.30 / 6.81 | 138 / 148 | 100 / 612 |
| 1,000 boxes, 1,000 changed a frame | 141 / 1,019 | 274 / 1,154 | 0.41 / 0.64 | 2.38 / 2.67 | **124 / 17** | 89 / 114 |
| 10,000 boxes, 1,000 changed a frame | 171 / 2,425 | 307 / 2,885 | 0.43 / 1.57 | 2.35 / 3.43 | **125 / 27** | 94 / 141 |
| 100,000 boxes, 1,000 changed a frame | 298 / 7,152 | 638 / 15,706 | 0.52 / 4.74 | 2.34 / 7.27 | 138 / 148 | 95 / 550 |

All ran at 119 to 120 frames a second, but AppKit with 2,000 paragraphs in a field each, at 61 to
65, and with 100,000 boxes, at 109 to 118.

## Where Aratu loses

- **Memory, by 1 to 3 MB**, in lists, feeds and small screens.
- **180 tiles that all turn:** 635 µs of the main thread against 454, and 0.53 s of processor
  against 0.42. Each turned tile was three layers of Core Animation, where AppKit has one.
- **Memory, once a scene is drawn with Metal:** 107 to 138 MB, of which the driver of the GPU holds
  56 ([memory of the Metal path](2026-12-22-metal-memory.md)). With 100,000 boxes AppKit takes
  more.

## Three suites again, with fewer layers

At `f868242`, at 8:10 the same morning: a box alone in its layer takes one layer of Core Animation,
the few boxes, pictures and texts of a layer have no groups (ADR-0009, version 2.1), and the pages
of text are as large as they need to be (ADR-0035, version 1.3). The same conditions, without the
dialog.

| | Main thread, median, µs | 99th percentile, µs | Processor, s | Peak memory, MB |
| --- | ---: | ---: | ---: | ---: |
| 180 tiles, all turning | **513 / 367** | **656 / 627** | **0.44 / 0.36** | **19 / 17** |
| 1,800 tiles, all turning | 1,654 / 2,234 | 2,000 / 2,826 | 1.22 / 1.42 | **106 / 20** |
| List, 1,000 rows, scrolled | 114 / 1,722 | 564 / 2,987 | 0.24 / 1.19 | **19 / 18** |
| List, 100,000 rows, flung | 269 / 2,311 | 998 / 3,558 | 0.30 / 1.51 | 19 / 19 |
| Feed, 1,000 posts, scrolled | 142 / 2,124 | 753 / 3,607 | 0.27 / 1.35 | **22 / 20** |
| Feed, 1,000 posts, flung | 329 / 2,492 | 1,080 / 3,764 | 0.34 / 1.61 | **24 / 21** |

The processor ran faster than three hours before, on both sides, so the two tables cannot be
compared row by row. In turns, 300 frames three times each, in windows so transparent that nobody
sees them: 180 tiles took 520 µs before, 435 after, and 306 in AppKit. What is left is what Aratu
does itself, a quarter of the frame, and the memory that both sides take with an active window.

At 9:20, after the runtime of the signals was entered once for each effect and panes were placed
without copies, the same three runs in turns: 405 µs before, 392 after, and 308 in AppKit. Our side
of the frame went from 94 to 84 µs. The rest, 308 µs, is what AppKit takes too: Core Animation, told
of 180 new transforms.

The main thread takes longer per frame here than in the pages of each suite, on both sides: with
nothing else running, the processor stays slow. A text of 20 paragraphs written while a build had
just ended took 166 µs per character in place of 373.
