# Cards that change places, on phones

**Date:** 2026-12-21; Android again on 2026-12-24, at the end
**Machine:** MacBook M4, macOS 26.6.2. iPhone 18 Pro simulator with iOS 27.0, and a Pixel 10
emulator with Android 17, neither of which is a phone: only the ratios between arms mean something.

Sixty cards of 66 points with a number, in rows of five. Every 0.8 s, in turn: all are shuffled,
four are taken, four new ones come in anywhere, and all are sorted. Each card goes to its new place
on a spring or an ease, and the ones that come and go fade. The arms deal the same cards in the same
order.

- **Aratu**, `examples/cards`: an `each` in a wrapping row, with `animate_layout` and `transition`
  on the card (ADR-0042).
- **UIKit**: a `UICollectionView` with a flow layout, and a diffable data source that animates the
  differences.
- **SwiftUI**: a `LazyVGrid`, changed inside `withAnimation(.spring)`, with a transition on the
  card.
- **Android Views**: a `ViewGroup` of `TextView`s, with `ChangeBounds` and `Fade` begun by
  `TransitionManager`.

The time a move takes is each toolkit's own in UIKit, 0.4 s in Views, and in Aratu and SwiftUI what
a spring of 2.5 Hz takes to rest, some 0.6 s.

The conditions are those of the [inbox](2026-12-21-ios-inbox.md): five interleaved runs of 10 s,
medians with the range, and the Mac was in use.

## iOS 27.0 simulator

`python3 bench/ios/run.py --suite cards --reps 5 --seconds 10`: medians, with the least and the
most.

| Measure | aratu | UIKit | SwiftUI |
| --- | ---: | ---: | ---: |
| Launch to first frame, ms | 712 (688 to 824) | 723 (662 to 740) | 814 (792 to 847) |
| CPU to launch, ms | 390 (370 to 410) | 390 (380 to 430) | 500 (490 to 510) |
| Process CPU, ms a second | 8.0 (8.0 to 9.0) | 15.0 (14.0 to 16.0) | 105.7 (99.8 to 107.7) |
| Compositor CPU, ms a second | 50 (50 to 51) | 49 (48 to 55) | 62 (60 to 63) |
| Peak memory, MB | 15 (15 to 15) | 19 (19 to 19) | 23 (23 to 23) |

## Android 17 emulator

`python3 bench/android/run.py --suite cards --reps 5 --seconds 10`

| Measure | aratu | Views |
| --- | ---: | ---: |
| Start, ms, 24 of each, in turns | 293 (237 to 363) | 288 (201 to 464) |
| Frames shown, a second | 42.3 (41.2 to 44.2) | 28.9 (26.8 to 29.5) |
| Process CPU, ms a frame | 1.6 (1.4 to 1.8) | 11.6 (11.0 to 12.5) |
| Process CPU, ms a second | 65 (59 to 76) | 334 (319 to 344) |
| SurfaceFlinger CPU, ms a second | 166 (156 to 185) | 119 (115 to 120) |
| Memory, PSS, MB | 24.6 (24.5 to 24.7) | 17.2 (17.1 to 17.3) |
| APK, MB | 3.47 | 0.02 |

The start was first 180 against 263 ms, which stopped short of Aratu's first frame: its window told
the system it was drawn before it (ADR-0033, version 1.3). The row above was measured again once it
waited for its frame, later the same day, 24 starts of each in turns.

## Reading them

On iOS Aratu and UIKit work alike: the motion is worked out once and handed to the compositor, which
plays it while the app sleeps. SwiftUI's process is busy all the way.

On Android nobody plays the motion for an app, so all draw every frame. Views change the bounds of
each card, which goes through layout and has it recorded again; Aratu draws the same buffers at
another offset. It shows more frames because its springs last longer. That is also why
SurfaceFlinger works more for it: it is given 42 frames a second against 29, 3.9 against 4.1 ms
each.

Aratu's process was at 9.9 ms a second on the Mac before the courses of a change were baked together
and the app woke once for them (ADR-0042), and at 7.8 after.

## Android again, on surfaces: 2026-12-24

Since the inbox went from Vulkan to surfaces that the system's compositor moves (ADR-0078), the
cards went back to Vulkan by themselves: each shuffle drew all of them again, and those that come
and go in every frame. Now a card is drawn once, wherever it goes and in whatever size (ADR-0080,
and ADR-0078, version 1.2). `python3 bench/android/run.py --suite cards --reps 5 --seconds 5` at
`4a94bf7`, on the same Mac and emulator, whose display is at 120 Hz now, with nobody at the Mac;
before is `8d32dc4`, with the same conditions, 3 hours earlier.

| Measure | before | aratu | Views |
| --- | ---: | ---: | ---: |
| Start, ms | 79 | 77 (60 to 92) | 100 (82 to 139) |
| Frames shown, a second | 99.4 | 89.9 (89.7 to 90.4) | 33.3 (33.1 to 34.3) |
| Process CPU, ms a frame | 0.6 | 0.2 (0.2 to 0.2) | 1.2 (1.1 to 1.3) |
| Process CPU, ms a second | 59 | 20 (18 to 22) | 42 (36 to 44) |
| SurfaceFlinger CPU, ms a second | 65 | 125 (123 to 127) | 28 (22 to 30) |
| Memory, PSS, MB | 31.3 | 17.5 (17.4 to 17.7) | 17.3 (17.2 to 17.4) |
| APK, MB | 3.03 | 2.97 | 0.02 |

**Reading.** The app does half the work of Views for 2.7 times the frames: of 521 frames in 6 s, 7
draw something. The compositor has sixty surfaces to put together where it had one, 1.4 ms a frame
against 0.8 for Views, and more frames of them. The memory is the same within what a boot of the
emulator changes, 0.2 MB behind here.
