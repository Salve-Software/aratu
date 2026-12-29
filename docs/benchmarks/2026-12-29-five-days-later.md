# What a frame costs, five days later

**Date:** 2026-12-29
**Machine:** MacBook M4, macOS 26.6.2, rustc 1.95.0. A Pixel 10 emulator with Android 17, and a simulator with iOS
27.0, on the same Mac. Neither is a phone: only the ratios between two builds mean something.

The [suite on both phones](2026-12-23-phones-xplat.md) and [those against AppKit](2026-12-24-macos-suites.md) were
measured on 2026-12-23 and 24. Some 1,100 commits came after them: text from right to left, masks, clips with round
corners, shadows inside, drags, sheets with stops, camera, media, maps, charts, texts with styles, SDKs of others, push.
This page has what they cost a frame that uses none of them, what was repaired, and what is still dearer.

## How it was counted

Instructions of the processor, by what macOS counts for a process (`proc_pid_rusage`). The same program gives the same
number twice, to less than 0.1% for a frame and to 1.2% for a first frame, so a loss of a tenth of a microsecond is
seen. Time shows none of this. Three builds, all with `--release`:

- **24 Dec:** `4a94bf7`, the last one of the suites on the phones
- **29 Dec, before:** `d55b00f`
- **29 Dec, after:** the commits of this day

Each screen is counted three times: Aratu alone, with what it gives to Core Animation, and with the painter of Android
([ADR-0078](../adrs/adr-0078-android-screens-as-surfaces.md)) and a compositor that only keeps what it is told.
A screen of 390 by 844 points at three pixels each. The first number is with 1,000 rows or boxes (100 cards or words
where so many make no sense), and the second with ten times as many.

## Instructions of a frame

### Aratu alone

| Thousands of instructions | 24 Dec | 29 Dec, before | 29 Dec, after | Against 24 Dec |
| --- | ---: | ---: | ---: | ---: |
| First frame, a page of cards | 4,020 / 10,183 | 3,195 / 8,959 | 3,194 / 8,820 | -20.5% / -13.4% |
| First frame, a list | 3,329 / 3,328 | 2,655 / 2,654 | 2,670 / 2,669 | -19.8% / -19.8% |
| First frame, a text | 1,601 / 3,410 | 1,369 / 3,251 | 1,373 / 3,213 | -14.2% / -5.8% |
| A list scrolls | 10.0 / 10.0 | 12.1 / 12.1 | 11.5 / 11.5 | **+15.2%** / **+15.1%** |
| A list scrolls fast | 34.8 / 34.8 | 38.3 / 38.3 | 37.3 / 37.3 | **+7.3%** / **+7.3%** |
| Measured rows scroll | 10.7 / 10.7 | 12.8 / 12.8 | 12.3 / 12.3 | **+14.5%** / **+14.5%** |
| A page of cards scrolls | 7.1 / 8.9 | 8.2 / 10.0 | 7.8 / 9.6 | **+9.0%** / **+7.1%** |
| A finger scrolls a list | 29.8 / 29.8 | 39.0 / 39.0 | 35.9 / 35.9 | **+20.5%** / **+20.5%** |
| A letter in a field | 49.8 / 49.9 | 53.4 / 53.6 | 52.6 / 52.8 | **+5.8%** / **+5.7%** |
| A letter in a long text | 233 / 1,357 | 246 / 1,404 | 242 / 1,367 | **+3.8%** / +0.7% |
| One text changes | 11.8 / 11.8 | 13.0 / 13.0 | 12.5 / 12.5 | **+6.0%** / **+6.0%** |
| One color changes | 3.4 / 3.4 | 4.4 / 4.4 | 3.9 / 3.9 | **+15.5%** / **+15.5%** |
| One box pushes the rest | 74.5 / 692 | 81.8 / 750 | 78.1 / 718 | **+4.7%** / **+3.8%** |
| All colors change | 51.7 / 491 | 51.3 / 478 | 50.8 / 477 | -1.7% / -2.7% |
| Cards on springs | 16.1 / 137 | 17.7 / 144 | 17.2 / 142 | **+6.7%** / **+4.1%** |
| Nothing happens | 2.5 / 2.5 | 1.2 / 1.2 | 1.1 / 1.1 | -54.5% / -54.5% |

### With Core Animation

| Thousands of instructions | 24 Dec | 29 Dec, before | 29 Dec, after | Against 24 Dec |
| --- | ---: | ---: | ---: | ---: |
| First frame, a page of cards | 7,331 / 22,346 | 6,535 / 21,393 | 6,511 / 21,104 | -11.2% / -5.6% |
| First frame, a list | 6,048 / 6,048 | 5,427 / 5,416 | 5,382 / 5,370 | -11.0% / -11.2% |
| First frame, a text | 2,619 / 5,051 | 2,404 / 4,998 | 2,405 / 4,949 | -8.2% / -2.0% |
| A list scrolls | 38.4 / 38.3 | 41.8 / 41.6 | 40.8 / 40.8 | **+6.4%** / **+6.8%** |
| A list scrolls fast | 166 / 166 | 177 / 177 | 175 / 175 | **+5.5%** / **+5.5%** |
| Measured rows scroll | 38.8 / 38.8 | 42.4 / 42.4 | 41.6 / 41.6 | **+7.0%** / **+7.0%** |
| A page of cards scrolls | 15.6 / 17.9 | 16.6 / 18.9 | 16.1 / 18.4 | **+3.6%** / **+3.1%** |
| A finger scrolls a list | 50.3 / 50.1 | 59.8 / 60.0 | 56.3 / 56.3 | **+12.0%** / **+12.4%** |
| A letter in a field | 294 / 218 | 298 / 223 | 297 / 221 | **+1.2%** / **+1.3%** |
| A letter in a long text | 853 / 2,073 | 960 / 2,256 | 947 / 2,206 | **+11.0%** / **+6.4%** |
| One text changes | 75.0 / 75.0 | 77.6 / 77.6 | 75.9 / 75.9 | **+1.2%** / **+1.2%** |
| One color changes | 20.2 / 20.3 | 21.5 / 21.6 | 20.5 / 20.5 | **+1.2%** / **+1.2%** |
| One box pushes the rest | 196 / 1,850 | 203 / 1,907 | 200 / 1,876 | **+2.0%** / **+1.4%** |
| All colors change | 356 / 3,419 | 400 / 3,852 | 344 / 3,285 | -3.6% / -3.9% |
| Cards on springs | 33.9 / 302 | 33.8 / 293 | 33.4 / 293 | -1.4% / -3.1% |
| Nothing happens | 4.5 / 4.5 | 3.1 / 3.1 | 3.0 / 3.0 | -33.3% / -33.3% |

### With the painter of Android

| Thousands of instructions | 24 Dec | 29 Dec, before | 29 Dec, after | Against 24 Dec |
| --- | ---: | ---: | ---: | ---: |
| First frame, a page of cards | 49,639 / 56,288 | 15,326 / 21,846 | 13,589 / 19,875 | -72.6% / -64.7% |
| First frame, a list | 45,458 / 45,432 | 12,410 / 12,452 | 11,475 / 11,428 | -74.8% / -74.8% |
| First frame, a text | 11,296 / 24,955 | 11,206 / 26,435 | 10,640 / 23,900 | -5.8% / -4.2% |
| A list scrolls | 1,244 / 1,244 | 281 / 280 | 250 / 249 | -79.9% / -80.0% |
| A list scrolls fast | 6,186 / 6,185 | 1,191 / 1,195 | 1,058 / 1,058 | -82.9% / -82.9% |
| Measured rows scroll | 1,245 / 1,245 | 282 / 282 | 247 / 247 | -80.1% / -80.1% |
| A page of cards scrolls | 291 / 315 | 84.1 / 91.8 | 72.9 / 78.7 | -75.0% / -75.0% |
| A finger scrolls a list | 685 / 685 | 190 / 189 | 168 / 168 | -75.5% / -75.5% |
| A letter in a field | 143 / 283 | 153 / 294 | 117 / 120 | -18.0% / -57.7% |
| A letter in a long text | 3,700 / 6,927 | 4,063 / 8,055 | 3,735 / 7,145 | +0.9% / **+3.2%** |
| One text changes | 139 / 397 | 185 / 506 | 74.9 / 83.0 | -46.2% / -79.1% |
| One color changes | 163 / 421 | 228 / 548 | 108 / 116 | -33.7% / -72.4% |
| One box pushes the rest | 3,204 / 5,017 | 3,735 / 6,069 | 2,676 / 5,008 | -16.5% / -0.2% |
| All colors change | 12,025 / 68,742 | 5,306 / 24,922 | 4,694 / 23,602 | -61.0% / -65.7% |
| Cards on springs | 52.6 / 280 | 63.7 / 357 | 45.5 / 272 | -13.7% / -2.7% |
| Nothing happens | 7.1 / 7.1 | 7.2 / 7.2 | 6.5 / 6.5 | -8.1% / -8.1% |

In the geometric mean of the 32 counts a frame takes 2.1% fewer instructions than on 24 December for Aratu alone,
1.6% fewer with Core Animation, and 59% fewer with the painter of Android. That morning it was 1.1% and 1.3%
more for the first two.

## What had become dearer, and why

- **Boxes and letters looked at again and again.** With the painter of Android each frame went over every box and
  letter of a layer that had changed, up to three times: for its bounds, for what a tile shows, and for where to begin.
  A color that changes beside 10,000 boxes took 548,000 instructions, and takes 109,000. Each page of 64 slots now
  knows its bounds, so that a page that says nothing is passed over (ADR-0077, version 2.5).
- **The place of a layer worked out six times a frame**, once for each question about it.
- **Corners told again for a change of color.** Since each corner may have a radius of its own, a box of Core Animation
  that only got another color went through its corners as well.
- **700 bytes of a finger copied twice as it moves**, after it had learned about drags, pinches and native views.
- **What starts seldom asked for in each frame**: things that arrive, fly between screens, or follow a track. One
  question now stands for some of them.
- **What changed at once was measured once for each element around it.** An element that changed was measured, to know
  whether its parent has to be laid out again, also where the parent had changed itself. In 80 boxes in one another that
  all got another padding this was done 1,601 times, and is done 162 times now.
- **A text that only moved was asked again** for its rows, how tall they are, and where they stand in their element.
- **Closing a screen asked each element for what few have**: a picture with shades, the layer of a border, handlers of
  20 kinds in as many tables. It had come to cost 18 to 31% more.
- **Each text looked for its fonts, and for how tall its rows are**, though a screen has a handful of styles. The last
  eight are kept. And each was gone through five times, a byte at a time, for spaces, ends of lines and letters from
  right to left. One look tells all of it, 32 bytes at once.
- **Core Animation copied the letters of a page.** It shows an image as it is only if each of its rows is a multiple of
  64 bytes, and the pages of a text had any width. On the simulator the text screens took half a millisecond more.
- **A box that got another size was shown to Core Animation as if its style had changed too.** The fill and the border
  of one with square corners go along with its layer by themselves.
- **A text that went along with its element was read from six parts of the memory.** They are in one line of the cache
  now. No count of instructions told that: it was seen in the cycles of frames that find nothing in the caches.
- **The functions of the library were in the order of 24 December.** `aratu build` puts those that run first side by
  side ([ADR-0079](../adrs/adr-0079-the-functions-that-run-side-by-side.md)), by a list of names, and a third of the
  names were gone. With a new one 1 MB less of the package is in memory.
- **A stretched picture was widened to 16 bits again for each pixel beside a texel**, one channel at a time. A row of it
  is widened once, which took 20% off the first frame of a map.

Four faults were found on the way, which no test had seen. A text in the middle of a taller element was a pixel higher
in one place than in another, at a scale such as 2.625. A line between rows stayed on an element that had left them. A
mask that goes by how much it covers did not fade with a gradient, and a group that fades did not do so in the shadow of
a small icon.

## The screens of the suite, without a window

The suite on the phones opens, changes and closes eleven screens. Here Aratu alone is counted, at the sizes S and L:

| Thousands of instructions | 24 Dec | 29 Dec, before | 29 Dec, after | Against 24 Dec |
| --- | ---: | ---: | ---: | ---: |
| A narrower page | 516 / 4,528 | 482 / 4,202 | 447 / 3,897 | -13% / -14% |
| As wide as before again | 360 / 3,118 | 442 / 3,834 | 406 / 3,524 | **+13%** / **+13%** |
| Another style for every element | 1,346 / 8,739 | 1,653 / 9,237 | 665 / 5,774 | -51% / -34% |
| The former style again | 940 / 9,377 | 1,026 / 10,215 | 665 / 5,980 | -29% / -36% |
| 100 more tiles | 2,922 / 8,887 | 3,092 / 9,774 | 2,931 / 8,702 | +0% / -2% |
| 100 fewer tiles | 1,585 / 7,611 | 1,674 / 8,404 | 1,520 / 7,337 | -4% / -4% |
| The 11 screens opened, in the mean | 1,901 / 12,404 | 1,833 / 11,710 | 1,797 / 11,484 | -5% / -7% |
| The 11 screens closed, in the mean | 201 / 1,116 | 209 / 1,287 | 166 / 979 | -17% / -12% |

An instruction that waits for memory counts as any other. So the same screens were run for their cycles too: as in a
loop, and each time after 64 MB of something else had gone through the caches, as after a rest.

| Cycles against 24 December, S / M / L | As in a loop | With empty caches |
| --- | ---: | ---: |
| The 11 screens opened | -8% / -11% / -12% | +0% / -8% / -13% |
| Closed | -20% / -17% / -16% | -11% / -24% / -34% |
| Changed | -21% / -19% / -22% | -7% / -11% / -21% |

## Where Aratu is still dearer than on 24 December

What is left are some 40 small questions of 25 features, such as whether the app is mirrored, whether something of the
row is dragged, or whether a mask lies over the layer. They are 500 instructions for a color, 1,500 for a list that
scrolls and 6,100 for a finger on it: 0.1 to 1 µs of a frame of 8,333.

A page of 3,280 elements that is as wide as before again takes 13% more, 0.1 ms. The layout goes through all of them,
and asks each for margins, insets and lines between rows, which no element had on 24 December.

A letter in a long text takes 8 to 11% more with Core Animation. Half of it is the caret, which a tap puts at the end
of a word since 25 December, as UIKit does: the letters go elsewhere in the text, and move more of it.

## The newer features, by their own frames

No suite had a chart, a map or a text with styles. `bench/frames` has them since this day
([ADR-0155](../adrs/adr-0155-a-frame-that-became-dearer-fails.md)). Thousands of instructions, counted by Callgrind on
Linux, before and after what the first counts led to:

| Thousands of instructions | Alone, before | Alone, after | Painter of Android, before | After |
| --- | ---: | ---: | ---: | ---: |
| First frame, a chart | 1,814 / 2,793 | 1,778 / 2,734 | 9,960 / 10,872 | 5,500 / 6,364 |
| Its line comes in | 671 / 2,019 | 244 / 1,023 | 2,095 / 3,414 | 516 / 1,323 |
| Bars come in | 2,824 / 4,626 | 671 / 4,369 | 6,980 / 9,072 | 2,666 / 7,398 |
| A chart gets a value | 525 / 6,730 | 501 / 2,302 | 560 / 12,794 | 538 / 2,338 |
| A finger reads a chart | 15.5 / 24.4 | 14.6 / 23.6 | 29.8 / 39.0 | 27.4 / 36.7 |
| First frame, a map with pins | 1,321 / 4,341 | 1,224 / 2,858 | 90,688 / 104,931 | 49,789 / 63,092 |
| A map moves | 52.5 / 279 | 36.8 / 105 | 192 / 2,755 | 82.9 / 428 |
| A map comes closer | 56.6 / 262 | 49.2 / 178 | 4,986 / 6,593 | 2,697 / 4,186 |
| A letter in a text with styles | 190 / 349 | 189 / 348 | 1,373 / 1,534 | 1,256 / 1,417 |

- **A chart compared each name with all others**, when it was made and at each change. One of 1,000 names took 31
  million instructions for a value, and 6.7 since it finds them in a table.
- **A map and its pins were put on whole pixels each by itself.** So a pin was a pixel off its place in every third
  frame, and the painter of Android took it for something that goes its own way: the pins fell apart into groups, came
  back together, and were drawn again. All of a map goes by the same pixels now, and a drag draws nothing.
- **A small layer at the edge of the window counted as something that scrolls** (ADR-0078, version 1.9).
- **Opaque texels were blended with what they hide.** Sixteen at a time are copied, and as many clear ones passed over.
  All images have this from now on, not only the tiles of a map.
- **A chart that comes in was painted whole in each frame**, for its bars are one path and its lines are cut by a box
  that gets wider. A canvas is painted only between the steps of its paths that differ
  ([ADR-0085](../adrs/adr-0085-drawings-by-the-app.md), version 1.2).

### What each adds to a small app

On Android, as it ships, against an app with a text and two buttons, whose library has 3.75 MB. Memory is what the app
holds more of (PSS) six seconds after it was opened.

| It also has | Library, KB | Memory, MB |
| --- | ---: | ---: |
| An icon | 149 | 0.2 |
| A camera, not yet allowed | 173 | 0.4 |
| A canvas | 209 | 0.5 |
| A text with styles, to write in | 354 | 0.8 |
| A film | 122 | 1.3 |
| A map | 359 | 1.3 |
| A database | 1,253 | 1.6 |
| Push, with Firebase | 188 | 2.1 |
| A chart as large as the screen | 407 | 5.6 |
| A web page | 47 | 53 |
| All features in `Cargo.toml`, and none used | 185 | 2.3 |

- **A chart keeps its picture**, 4.6 MB of the 5.6, as a part of it is drawn again when something over it moves.
- **A web page is the browser of Android**, which runs in the app.
- **What is asked for and not used** is what the system may start the app for: files that come while it is away, and its
  work without a screen. Of the memory 2.1 MB are Firebase, which begins with the app.

## The suite on Android

The Android 17 emulator at 120 Hz, as in the [first comparison](2026-12-23-phones-xplat.md): ten measures of each case
after three that do not count, the apps one after the other on one boot. In ms, where 8.3 is one frame and the least
that the suite can show.

| Mount | Aratu | 24 Dec | Views | Compose | NitroUI |
| --- | ---: | ---: | ---: | ---: | ---: |
| Boxes inside boxes, L | **8.4** | 8.4 | 8.3 | 16.6 | 9.2 |
| A tree, L | **8.4** | 8.4 | 67.9 | 36.8 | 101.5 |
| Tiles that wrap, M | **8.4** | 8.7 | 96.6 | 61.7 | 104.9 |
| Tiles that wrap, L | **8.4** | 8.4 | 293.2 | 135.7 | 275.9 |
| A dashboard, L | **8.4** | 8.4 | 52.3 | 43.2 | 120.2 |
| Paragraphs, L | **8.4** | 8.5 | 60.0 | 64.6 | 67.0 |
| Cards with shadows and gradients, L | **8.5** | 8.4 | 70.8 | 63.4 | 130.3 |
| A plain page that scrolls, L | **8.4** | 8.6 | 113.8 | 92.5 | 209.1 |

| Change, L | Aratu | 24 Dec | Views | Compose | NitroUI |
| --- | ---: | ---: | ---: | ---: | ---: |
| A narrower page | **8.2** | 8.4 | 12.0 | 16.7 | 26.6 |
| Another style for every element | **8.4** | 8.4 | 45.2 | 18.9 | 36.6 |
| 100 more tiles | **8.4** | 8.4 | 20.8 | 67.4 | 38.0 |
| 100 fewer tiles | **8.3** | 8.5 | 8.3 | 645.6 | 26.7 |

The geometric mean of the 51 medians is 8.4 ms for both builds of Aratu, 18.5 for Views, 28.6 for Compose and 25.1 for
NitroUI: 2.2, 3.4 and 3.0 times as long. After the suite the process holds 25.3 MB of PSS, and 28.2 on 24 December.
Views holds 48.3, Compose 71.3 and NitroUI 102.6.

A frame of 120 Hz hides what is below 8.33 ms. So both builds of Aratu ran again in turns, twice, for the work of the
thread of the app: the layout, and what tells the thread that draws.

| Work of a frame, L, median in ms | 24 Dec | 29 Dec |
| --- | ---: | ---: |
| Boxes inside boxes | 0.21 | 0.17 |
| A tree | 1.12 | 0.45 |
| Tiles that wrap | 2.76 | 2.31 |
| A dashboard | 1.46 | 0.84 |
| Paragraphs | 3.13 | 1.76 |
| Cards with shadows and gradients | 2.86 | 1.53 |
| A plain page that scrolls | 3.06 | 2.51 |
| A narrower page | 0.37 | 0.26 |
| Another style for every element | 0.82 | 0.59 |
| 100 more tiles | 1.20 | 1.16 |
| 100 fewer tiles | 0.97 | 1.11 |

In the geometric mean of all 51 mounts and changes the median is 28% less than on 24 December, and that of the fastest
quarter 21% less. Of 1,020 frames 2 took longer than 8.33 ms, and 5 before.

**An emulator that rests is slow in another way each time.** After the pause between two measures macOS runs it on the
efficiency cores, now and then for a whole case, so that the same build took twice as long as itself, and the new one
seemed 12% slower than the old one. So each processor of the emulator was kept busy, for the last table with something
that weighs nothing (`chrt -i 0`). What weighs a little (`nice -n 19`) has the two threads of the app on one processor.

## The suite on iOS

The simulator shows 60 frames in a second at most, so that every case takes 16.7 ms, as on 24 December. What differs is
the work of a frame, which the suite does not ask for: the layout, and what tells Core Animation. Both builds ran twice,
in both orders, with ten measures of each case. After a pause the simulator goes on now on the fast cores of the Mac and
now on the slow ones, so these are the means of the fastest quarter:

| Work of a frame, L, ms | 24 Dec | 29 Dec |
| --- | ---: | ---: |
| Boxes inside boxes | 0.17 | 0.21 |
| A tree | 1.04 | 0.94 |
| Tiles that wrap | 2.83 | 2.83 |
| A dashboard | 1.30 | 1.27 |
| Paragraphs | 2.69 | 2.23 |
| Cards with shadows and gradients | 1.99 | 1.73 |
| A plain page that scrolls | 2.71 | 2.45 |
| A narrower page | 0.92 | 0.91 |
| As wide as before again | 0.89 | 0.89 |
| Another style for every element | 1.91 | 1.89 |
| The former style again | 1.92 | 1.88 |
| 100 more tiles | 1.21 | 1.16 |
| 100 fewer tiles | 1.16 | 1.00 |

In the geometric mean of all 51 mounts and changes it is 5% less than on 24 December. Of 1,020 frames 21 took longer
than 8.33 ms, and 24 before.

## The size

The library of the app of the suite, which had not changed itself, had grown from 3.15 MB to 4.19, and has 3.86 since
then ([sizes](2026-12-21-library-size.md)). What is left is for what every app has: gestures, screens, texts from right
to left, and what the user set for all apps. Of the package 3.37 MB were in memory once the app was open, and 2.39 with
the functions in their new order. On 24 December it was 2.13.

## What was not measured

- **The suites on macOS.** They open windows for a quarter of an hour, and somebody worked at this Mac.
- **A phone.** An emulator and a simulator run on the processor of a Mac.
- **The other toolkits on iOS**, which have not changed since the first comparison.
