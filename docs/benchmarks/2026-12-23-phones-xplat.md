# The suite xplat-benchmarks, on both phones

**Date:** 2026-12-23
**Machine:** MacBook M4, macOS 26.6.2. An iPhone 18 Pro simulator with iOS 27.0, whose display runs
at 60 Hz, and a Pixel 10 emulator with Android 17, at 120 Hz and drawing on the GPU of the Mac.
Neither is a phone: only the ratios between arms mean something.
**Aratu:** `ship` profile, commit `43fca6d` on iOS and `8df487b` on Android. **Suite:** commit
`5f73f7e`

[xplat-benchmarks](https://github.com/triniwiz/xplat-benchmarks) mounts and changes the same screens
in many toolkits. Each app makes the same data from a seed, and a time goes from the request to the
first frame after the layout of the last element. The least it can show is one frame: 16.7 ms on
iOS, and 8.3 on Android.

- **Aratu**, `bench/rivals/xplat`
- **UIKit**, with Auto Layout and stack views, and **SwiftUI**
- **Views**, with Kotlin, and **Compose**
- **NitroUI** 0.7.0, with React 19.3 on Static Hermes; the suite asks for 0.2.0, an older one

The arms are those of the suite, built as it says. Medians of ten measures a round, after three that
do not count: two rounds each on Android, and on iOS one, and three of Aratu. In ms. The sizes S, M
and L are 364, 1,093 and 3,280 elements in the tree, 250, 1,000 and 2,500 tiles, and 50, 200 and 600
paragraphs.

For 120 Hz the emulator starts with `-no-snapshot -vsync-rate 120 -gpu host`, and the settings
`peak_refresh_rate` and `min_refresh_rate` are 120, or the system holds the other apps to 60.

## Android 17 emulator, 120 Hz

| Mount | Aratu | Views | Compose | NitroUI |
| --- | ---: | ---: | ---: | ---: |
| Boxes inside boxes, L | **8.4** | 9.8 | 16.5 | 15.2 |
| A tree, L | **8.3** | 87.5 | 46.9 | 87.7 |
| Tiles that wrap, M | **8.3** | 94.8 | 70.6 | 106.9 |
| Tiles that wrap, L | **8.2** | 279.0 | 140.8 | 256.4 |
| A dashboard, L | **8.3** | 66.9 | 56.7 | 115.6 |
| Paragraphs, L | **8.3** | 68.7 | 71.9 | 76.5 |
| Cards with shadows and gradients, L | **8.3** | 83.2 | 69.2 | 131.6 |
| A plain page that scrolls, L | **8.3** | 120.5 | 93.0 | 203.0 |

| Change, L | Aratu | Views | Compose | NitroUI |
| --- | ---: | ---: | ---: | ---: |
| A narrower page | **8.4** | 13.2 | 16.6 | 22.6 |
| Another style for every element | **8.4** | 39.1 | 17.5 | 29.1 |
| 100 more tiles | **8.2** | 20.4 | 53.0 | 32.9 |
| 100 fewer tiles | **8.4** | 8.7 | 519.0 | 21.6 |

After the suite the process holds 28.9 MB of PSS (Aratu), 50.8 (Views), 74.2 (Compose) and 106.3
(NitroUI).

## iOS 27.0 simulator, 60 Hz

| Mount | Aratu | UIKit | SwiftUI | NitroUI |
| --- | ---: | ---: | ---: | ---: |
| Boxes inside boxes, L | **16.7** | 49.9 | 32.6 | 23.6 |
| A tree, L | **16.7** | 199.4 | 279.5 | 99.6 |
| Tiles that wrap, M | **16.7** | 496.3 | 158.5 | 232.9 |
| Tiles that wrap, L | **16.7** | 1,589.8 | 410.0 | 633.1 |
| A dashboard, L | **16.7** | 1,273.6 | 108.0 | 158.2 |
| Paragraphs, L | **16.6** | 499.5 | 141.3 | 249.5 |
| Cards with shadows and gradients, L | **16.7** | 2,968.3 | 191.5 | 266.2 |
| A plain page that scrolls, L | **16.7** | — | 333.4 | 484.1 |

| Change, L | Aratu | UIKit | SwiftUI | NitroUI |
| --- | ---: | ---: | ---: | ---: |
| A narrower page | **16.6** | 33.3 | 150.0 | 16.7 |
| Another style for every element | **16.7** | 83.3 | 199.4 | 20.0 |
| 100 more tiles | **16.7** | 100.0 | 166.6 | 50.0 |
| 100 fewer tiles | **16.7** | 75.5 | 82.8 | 16.8 |

UIKit did not finish the last scenario in the time that the suite gives.

## All of it

The geometric mean of the 51 medians of each platform, against Aratu's:

| | Times as long |
| --- | ---: |
| UIKit | 5.05 |
| SwiftUI | 3.87 |
| NitroUI, iOS | 2.86 |
| Compose | 3.67 |
| NitroUI, Android | 3.33 |
| Views | 2.70 |

No other arm is faster than Aratu by more than 0.6 ms in any case. Each median of
Aratu's is one frame, so only a faster display would tell its cases apart.

## Within a frame

The work of Aratu's frame, which the suite does not ask for: layout, and what tells the drawing
thread or Core Animation.

| | Frames | Median | 95th percentile | Longest | Longer than 8.33 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Android | 1,020 | 0.8 | 4.1 | 6.9 | 0 |
| iOS | 1,530 | 3.2 | 10.9 | 19.6 | 140 |

On iOS the largest size of five mounts goes past 8.33 ms: tiles (12.5), paragraphs (8.6), cards
(8.8), the plain page (11.6) and tiles that are changed (13.8). After the pause between two measures
the simulator runs these frames wholly on the efficiency cores of the M4, as the counters of cycles
by kind of core say. The frame that mounts 2,500 tiles takes a performance core 11 million cycles,
2.5 ms at its full clock.

## Android without Vulkan, 2026-12-24

At commit `4a94bf7` the app draws these screens with the processor into surfaces that the system
composes (ADR-0078), and Vulkan does not start. The same emulator at 120 Hz, two rounds, only
Aratu's arm:

- The 51 medians go from 8.28 to 8.63 ms: one frame each, as with Vulkan.
- After the suite the process holds 31.7 MB of PSS, against 28.9 with Vulkan and 50.8 of Views. The
  first version of the surfaces, a day before, kept 42.8.

## What changed during the day

- Android gave apps 60 Hz until they ask for more (ADR-0075), so the first runs were at 60 Hz.
- Elements are written to their columns as they are made (ADR-0076), and text far from sight is not
  looked at.
- On iOS text is shown as images in the simulator (ADR-0035), and only what is near the screen is in
  Core Animation (ADR-0009, version 2.0). The mounts with text took 23 to 50 ms this morning.

The apps take 3.0 MB (Aratu), 2.0 (Views), 6.5 (Compose) and 26.9 (NitroUI) on Android
(`2026-12-21-library-size.md`).
