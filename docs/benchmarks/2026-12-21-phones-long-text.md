# A long text against UIKit and Views, on the simulator and the emulator

**Date:** 2026-12-21; Android again on 2026-12-24, at the end.

`examples/article`, 200 paragraphs and some 100 KB of text, against the same one in the platform's
own views, with the same words, sizes and colors:

- **`whole`:** all of it in one text: `UITextView`, laid out by TextKit 2 where it shows, and a
  `TextView` in a `ScrollView`.
- **`labels`:** a text for each paragraph and title, 225 of them: a `UILabel` each in a
  `UIScrollView`, laid out by hand, and a `TextView` each in a `LinearLayout`.
- **`written`:** all of it in a field, with a character written before its first line on every
  refresh: the same `UITextView`, and an `EditText`.

In the first two the page is thrown at 3,000 points a second, down and back up, every 4 s.

A signal, not a verdict: no phone. The conditions are those of the inbox on
[iOS](2026-12-21-ios-inbox.md) and on [Android](2026-12-21-android-inbox.md): five interleaved runs
of 10 s, medians with the range, and the Mac was in use.

## iOS 27.0 simulator

`python3 bench/ios/run.py --suite article --reps 5 --seconds 10`

### `whole`

| Measure | aratu | `UITextView` |
| --- | ---: | ---: |
| Launch to first frame, ms | 1,018 (902 to 1,325) | 1,401 (860 to 1,892) |
| CPU to launch, ms | 580 (480 to 700) | 800 (530 to 910) |
| Process CPU, ms a second | 4.0 (3.0 to 5.0) | 148.6 (134.7 to 157.7) |
| Compositor CPU, ms a second | 51 (49 to 54) | 45 (44 to 48) |
| Peak memory, MB | 16 (16 to 17) | 25 (25 to 27) |

### `labels`

| Measure | aratu | `UILabel` |
| --- | ---: | ---: |
| Launch to first frame, ms | 931 (762 to 1,686) | 1,614 (947 to 2,238) |
| CPU to launch, ms | 480 (400 to 540) | 650 (580 to 800) |
| Process CPU, ms a second | 4.0 (3.0 to 4.0) | 34.9 (31.9 to 37.9) |
| Compositor CPU, ms a second | 52 (51 to 54) | 47 (46 to 49) |
| Peak memory, MB | 18 (18 to 18) | 161 (161 to 161) |

### `written`

| Measure | aratu | `UITextView` |
| --- | ---: | ---: |
| Launch to first frame, ms | 1,029 (853 to 1,919) | 1,171 (979 to 2,415) |
| CPU to launch, ms | 530 (440 to 680) | 690 (590 to 840) |
| Process CPU, ms a second | 38.9 (37.9 to 44.9) | 227.9 (225.9 to 231.2) |
| Compositor CPU, ms a second | 103 (99 to 107) | 64 (62 to 65) |
| Peak memory, MB | 17 (17 to 17) | 24 (23 to 25) |

## Android 17 emulator

`python3 bench/android/run.py --suite article --reps 5 --seconds 10`

### `whole`

| Measure | aratu | `TextView` |
| --- | ---: | ---: |
| Start, ms, 24 of each, in turns | 350 (296 to 427) | 549 (454 to 682) |
| Frames shown, a second | 11.0 (10.1 to 12.4) | 8.7 (7.2 to 11.0) |
| Process CPU, ms a frame | 5.8 (4.0 to 7.5) | 25.5 (22.1 to 28.9) |
| Process CPU, ms a second | 59 (50 to 77) | 215 (208 to 256) |
| SurfaceFlinger CPU, ms a second | 116 (108 to 137) | 160 (129 to 178) |
| Memory, PSS, MB | 30.0 (30.0 to 30.1) | 18.0 (17.9 to 22.3) |

### `labels`

| Measure | aratu | `TextView`s |
| --- | ---: | ---: |
| Start, ms, 24 of each, in turns | 316 (280 to 372) | 364 (284 to 542) |
| Frames shown, a second | 12.0 (9.9 to 12.4) | 11.7 (10.3 to 13.0) |
| Process CPU, ms a frame | 5.2 (4.1 to 6.0) | 20.8 (17.7 to 23.7) |
| Process CPU, ms a second | 60 (50 to 64) | 243 (228 to 247) |
| SurfaceFlinger CPU, ms a second | 116 (107 to 127) | 129 (102 to 152) |
| Memory, PSS, MB | 28.8 (28.7 to 28.9) | 19.3 (19.2 to 19.3) |

### `written`

| Measure | aratu | `EditText` |
| --- | ---: | ---: |
| Start, ms, 24 of each, in turns | 256 (241 to 300) | 268 (250 to 337) |
| Frames shown, a second | 25.9 (22.4 to 33.1) | 24.2 (14.6 to 33.3) |
| Process CPU, ms a frame | 15.3 (10.6 to 18.0) | 37.8 (25.7 to 58.0) |
| Process CPU, ms a second | 395 (349 to 426) | 856 (747 to 916) |
| SurfaceFlinger CPU, ms a second | 395 (300 to 414) | 421 (285 to 466) |
| Memory, PSS, MB | 27.8 (27.8 to 27.9) | 19.5 (18.7 to 19.9) |

The starts were first 1,350, 979 and 1,342 ms against 1,925, 1,410 and 1,852, with the Mac busier,
and Aratu's stopped short of its first frame: its window told the system it was drawn before it
(ADR-0033, version 1.3). The rows above were measured again once it waited for its frame, later the
same day, 24 starts of each in turns.

## Reading them

**Reading.** On iOS the page is told its way when it is thrown and Core Animation takes it there
(ADR-0036); the app wakes for the rows that come near sight (ADR-0040). `UITextView` lays out and
draws lines on the main thread as it moves, 37 times the CPU. Labels are drawn once and kept, all of
them, which costs less while scrolling and 161 MB. On Android both draw every frame. The device's
own `TextView` records its lines again as it moves; Aratu has them as instances and changes the ones
that came.

**Writing.** A character changes the rest of its line in both. Aratu puts that line together again
and nothing else (ADR-0023); UIKit and Views lay out and draw more. Its compositor works more here
on iOS, 103 against 64 ms a second, and why was not found out.

**Memory.** Behind on Android by 8 to 12 MB, as in the inbox, whose report says where they are.

What this does not show: a finger, a phone's display at 120 Hz, and pages with images.

## Android again, on surfaces: 2026-12-24

The page is made of surfaces that the system's compositor moves now, drawn by the processor
(ADR-0077, ADR-0078). `python3 bench/android/run.py --suite article --reps 5 --seconds 5` at
`4a94bf7`, on the same Mac and emulator, whose display is at 120 Hz now, with nobody at the Mac.

### `whole`

| Measure | aratu | `TextView` |
| --- | ---: | ---: |
| Start, ms | 76 (63 to 113) | 169 (167 to 187) |
| Frames shown, a second | 43.3 (42.4 to 44.2) | 23.0 (23.0 to 23.2) |
| Process CPU, ms a frame | 0.1 (0.1 to 0.1) | 1.3 (1.1 to 1.5) |
| Process CPU, ms a second | 6 (6 to 6) | 30 (26 to 36) |
| SurfaceFlinger CPU, ms a second | 32 (30 to 32) | 20 (16 to 24) |
| Memory, PSS, MB | 17.5 (17.3 to 17.7) | 23.3 (23.2 to 23.3) |

### `labels`

| Measure | aratu | `TextView`s |
| --- | ---: | ---: |
| Start, ms | 80 (76 to 92) | 125 (108 to 135) |
| Frames shown, a second | 43.0 (42.8 to 43.2) | 23.8 (23.6 to 24.0) |
| Process CPU, ms a frame | 0.1 (0.1 to 0.2) | 1.2 (1.0 to 1.3) |
| Process CPU, ms a second | 6 (6 to 8) | 28 (24 to 32) |
| SurfaceFlinger CPU, ms a second | 30 (28 to 32) | 18 (18 to 20) |
| Memory, PSS, MB | 18.2 (18.1 to 18.6) | 20.3 (20.2 to 20.3) |

### `written`

| Measure | aratu | `EditText` |
| --- | ---: | ---: |
| Start, ms | 89 (88 to 99) | 105 (92 to 112) |
| Frames shown, a second | 121.3 (120.7 to 121.5) | 60.8 (60.8 to 60.9) |
| Process CPU, ms a frame | 1.1 (1.1 to 1.1) | 2.2 (2.1 to 2.2) |
| Process CPU, ms a second | 131 (127 to 133) | 133 (129 to 137) |
| SurfaceFlinger CPU, ms a second | 62 (61 to 63) | 36 (34 to 44) |
| Memory, PSS, MB | 19.7 (19.5 to 19.7) | 20.5 (19.3 to 20.8) |

**Reading.** The memory that was behind by 8 to 12 MB is ahead by 1 to 6. The compositor works more
a second, for it is given twice the frames, and as much for each: 0.7 and 0.9 ms.

### With no glyphs kept in a paragraph

The same command at `64733aa`, later the same morning: paragraphs keep how their text breaks and not
each glyph (ADR-0023, version 1.4), and text pages are as wide as their lines (ADR-0035, version
1.2).

| Memory, PSS, MB | aratu | views | aratu before |
| --- | ---: | ---: | ---: |
| `whole` | 14.4 (14.4 to 14.7) | 21.6 (21.6 to 21.8) | 17.5 |
| `labels` | 14.9 (14.8 to 15.1) | 18.7 (18.6 to 18.7) | 18.2 |
| `written` | 15.0 (14.9 to 25.1) | 18.9 (18.2 to 19.6) | 19.7 |

Both sides took about twice the CPU for each frame that they took above, 2.4 and 3.3 ms in
`written`: the Mac had been alone all night and runs slower then. The build of `4a94bf7` and this
one, installed in turns four times each, took 2.4 ms both, and 17.1 against 15.2 MB.
