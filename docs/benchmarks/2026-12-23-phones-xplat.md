# The suite xplat-benchmarks, on both phones

**Date:** 2026-12-23
**Machine:** MacBook M4, macOS 26.6.2. iPhone 18 Pro simulator with iOS 27.0, and a Pixel 10
emulator with Android 17, neither of which is a phone: only the ratios between arms mean something.
**Aratu:** `ship` profile, commit `fb1798a`. **Suite:** commit `5f73f7e`

[xplat-benchmarks](https://github.com/triniwiz/xplat-benchmarks) mounts and changes the same screens
in many toolkits. Each app makes the same data from a seed, and a time goes from the request to the
first frame after the layout of the last element. At 60 Hz the least it can show is 16.7 ms.

- **Aratu**, `bench/rivals/xplat`
- **UIKit**, with Auto Layout and stack views, and **SwiftUI**
- **Views**, with Kotlin, and **Compose**
- **NitroUI** 0.2.0, with React 19.3 on Static Hermes

The arms are those of the suite, built as it says. Each ran one round of ten measures after three
that do not count, and Aratu three rounds on Android. Medians, in ms. The sizes S, M and L are 364,
1,093 and 3,280 elements in the tree, 250, 1,000 and 2,500 tiles, and 50, 200 and 600 paragraphs.

## iOS 27.0 simulator

| Mount | Aratu | UIKit | SwiftUI | NitroUI |
| --- | ---: | ---: | ---: | ---: |
| Boxes inside boxes, L | **16.7** | 49.9 | 33.1 | 16.8 |
| A tree, L | **16.4** | 199.4 | 282.7 | 82.8 |
| Tiles that wrap, M | **45.7** | 533.3 | 133.1 | 216.1 |
| Tiles that wrap, L | **49.3** | 1,581.3 | 383.1 | 659.6 |
| A dashboard, S | 24.0 | 50.2 | 32.9 | **16.9** |
| A dashboard, L | **23.2** | 1,269.5 | 116.0 | 151.8 |
| Paragraphs, L | **23.4** | 492.6 | 199.4 | 249.5 |
| Cards with shadows and gradients, L | **45.4** | 2,969.1 | 232.1 | 266.1 |
| A plain page that scrolls, L | **49.6** | — | 331.8 | 482.8 |

| Change, L | Aratu | UIKit | SwiftUI | NitroUI |
| --- | ---: | ---: | ---: | ---: |
| A narrower page | **16.4** | 33.3 | 148.7 | 16.7 |
| Another style for every element | **16.6** | 91.4 | 198.6 | 19.3 |
| 100 more tiles | **16.7** | 99.9 | 165.3 | 50.0 |
| 100 fewer tiles | **16.6** | 66.6 | 81.9 | 16.7 |

UIKit did not finish the last scenario in the time that the suite gives.

## Android 17 emulator

| Mount | Aratu | Views | Compose | NitroUI |
| --- | ---: | ---: | ---: | ---: |
| Boxes inside boxes, L | **16.7** | 17.9 | 33.5 | 21.7 |
| A tree, L | **19.5** | 78.8 | 37.5 | 112.0 |
| Tiles that wrap, M | **16.6** | 88.9 | 62.8 | 183.5 |
| Tiles that wrap, L | **16.7** | 273.9 | 123.5 | 292.0 |
| A dashboard, L | **16.6** | 55.3 | 49.0 | 154.0 |
| Paragraphs, L | **16.6** | 59.6 | 69.7 | 65.9 |
| Cards with shadows and gradients, L | **16.8** | 110.2 | 66.3 | 168.0 |
| A plain page that scrolls, L | **16.8** | 94.3 | 93.0 | 196.0 |

| Change, L | Aratu | Views | Compose | NitroUI |
| --- | ---: | ---: | ---: | ---: |
| A narrower page | 18.0 | **16.7** | 33.2 | 50.3 |
| Another style for every element | **16.5** | 52.6 | 32.8 | 42.0 |
| 100 more tiles | **16.7** | 33.3 | 63.8 | 47.3 |
| 100 fewer tiles | **16.7** | 17.6 | 539.9 | 31.0 |

## All of it

The geometric mean of the 51 medians of each platform, against Aratu's:

| | Times as long |
| --- | ---: |
| UIKit | 3.91 |
| SwiftUI | 3.30 |
| NitroUI, iOS | 2.13 |
| Compose | 2.58 |
| NitroUI, Android | 2.18 |
| Views | 1.79 |

Most of Aratu's medians are one frame, so a faster display would tell them apart more.

**Where Aratu is not the first**, by more than 1 ms: the small dashboard on iOS (24.0 ms, NitroUI
16.9), and on Android the largest page made narrower (18.0 ms, Views 16.7) and the smallest one with
another style (16.5 ms, NitroUI 15.3).

## Reading them

On iOS each mount with text takes Aratu 20 to 50 ms, of which 0.7 to 13 are its own work. A profile
has most of the rest in `CA::Transaction::commit`: for each run of text Core Animation asks the
simulator's surface server for the attributes of its `IOSurface`, over a message between processes.
On a phone that is a call to the kernel. This was not measured there.

On Android the drawing thread takes the messages of a frame while the app goes on (ADR-0057), and no
scenario takes a second frame but the largest tree.

**Before and after the refactoring of 2026-12-22**, for Aratu alone on Android, over 33 cases each:
the time to mount is 0.94 of what it was, the layout 0.84, and the layout with the message to the
drawing thread 0.54. No case got slower by more than 5% but the layout of the smallest cards, 0.44
ms against 0.34. The Mac was less busy in the second run, which explains a part of it.

The apps take 3.0 MB (Aratu), 2.0 (Views), 6.5 (Compose) and 26.9 (NitroUI) on Android
(`2026-12-21-library-size.md`).
