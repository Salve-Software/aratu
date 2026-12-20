# Aratu against AppKit on macOS: `tiles` scenario

**Date:** 2026-12-19. **Raw data:** `bench/results/2026-12-19-2354-tiles/` (after this round's
fixes) and `bench/results/2026-12-19-2327-tiles/` (before them).

First comparison of a screen made of elements, with layout, text and signals, and not just of loose
quads. It is still a signal, not a verdict: it is a Mac, on battery, with three repetitions.

## What each arm does

The same screen in both: a header with a title and a text counter, a bar, and a grid of 44-point
tiles. Every frame, 8 tiles change color and the counter changes.

- **aratu** is `examples/tiles` with the Metal backend; **aratu-wgpu** is the same with
  `--backend wgpu`.
- **appkit-tiles** is `bench/macos/appkit-tiles`: one `CALayer` per tile, `CATextLayer` for the
  title and the counter, everything changed inside a `CATransaction` without animation, on a
  `CADisplayLink` at 120 Hz. The count of lit tiles is maintained by adding and subtracting; in
  Aratu it is a `memo` that reads every tile.

## Conditions

- **date:** 2026-12-19 23:54 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** Battery Power
- **commit:** 0cff0d8
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **frames per run:** 600
- **repetitions:** 3, in forward and reverse order, after one warm-up run per arm; the table shows
  the median
- **display:** 120 Hz, window of 432 x 900 points (864 x 1800 pixels)
- **command:** `python3 bench/run.py --suite tiles --reps 3`

## Results

### `flip`, 180 elements (8 changing per frame)

| Measure | aratu | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 105 | 151 | 134 |
| Frames per second | 119.3 | 119.4 | 119.8 |
| Frame interval p99, ms | 8.98 | 9.05 | 8.36 |
| Late frames | 2 | 1 | 1 |
| Main-thread work p50, µs | 245 | 505 | 400 |
| Main-thread work p99, µs | 361 | 819 | 703 |
| Process CPU, s | 0.54 | 0.90 | 0.38 |
| WindowServer CPU, s | 2.44 | 2.38 | 2.39 |
| Peak memory, MB | 90 | 142 | 17 |

### `flip`, 1,800 elements (8 changing per frame)

| Measure | aratu | aratu-wgpu | appkit-tiles |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 121 | 162 | 135 |
| Frames per second | 119.3 | 119.4 | 119.9 |
| Frame interval p99, ms | 9.00 | 9.01 | 8.39 |
| Late frames | 1 | 1 | 1 |
| Main-thread work p50, µs | 336 | 652 | 735 |
| Main-thread work p99, µs | 527 | 1053 | 1463 |
| Process CPU, s | 0.61 | 1.00 | 0.58 |
| WindowServer CPU, s | 2.44 | 2.37 | 2.29 |
| Peak memory, MB | 94 | 145 | 18 |

## Reading

**Where Aratu wins.** Time to first frame (105 versus 134 ms) and main-thread work: 245 versus
400 µs with 180 tiles, 336 versus 735 µs with 1,800, and the tail follows the same proportion (p99
of 361 versus 703 µs, and 527 versus 1,463 µs).

**Where it loses.** Process CPU with few elements (0.54 versus 0.38 s), memory (90 versus 17 MB) and
frame pacing (interval p99 of 8.98 versus 8.36 ms). With 1,800 tiles, process CPU is close to a tie
(0.61 versus 0.58 s).

## What this round fixed

The first run of this scenario showed Aratu losing badly with 1,800 tiles. There were three costs
that grew with the size of the screen, and not with the size of the change:

| Main-thread work p50 | before | after |
| --- | ---: | ---: |
| 180 tiles | 373 µs | 245 µs |
| 1,800 tiles | 1,801 µs | 336 µs |

- **Signals.** Every tracked read was a linear search in the list of sources, and every new run
  undid and redid all the subscriptions. With 1,800 tiles, the update stage, which includes the
  `memo` that counts the lit tiles, cost 1.41 ms per frame; it dropped to 0.25 ms. Now the
  dependencies are edges in an arena, and a run that reads the same things touches none of them.
- **Placement.** Changing a text made layout walk all the nodes twice, once in taffy's rounding and
  once to place them. Now only the path to the node that changed is visited.
- **Fonts.** Startup read every installed font: 8 ms with the file cache warm and 82 ms cold. Now
  only the interface font is read, in 2.8 ms with the cache warm; the others come in when a text
  asks for them.

## Where the remaining CPU comes from

With 180 tiles, separating startup from the rest, each frame costs the Aratu process 750 µs of CPU
(450 in user mode, 300 in the kernel) and the AppKit process 525 µs (433 and 90). The difference is
almost all in the kernel. A minimal Swift program shows where it comes from
(`python3 bench/floor.py`); each row does only what it says, at 120 Hz, in a window of the same
size:

| What the program does per frame | user | kernel | total |
| --- | ---: | ---: | ---: |
| nothing, only receives the display link | 83 µs | 50 µs | 133 µs |
| changes the color of one `CALayer` | 200 µs | 83 µs | 283 µs |
| one Metal render pass into a texture, without presenting | 233 µs | 200 µs | 433 µs |
| the same, and the texture becomes the `contents` of a layer | 300 µs | 217 µs | 517 µs |
| the same, presented through `CAMetalLayer` | 383 µs | 317 µs | 700 µs |

`/usr/bin/time` counts in steps of 10 ms, so each number has an error of about 17 µs per frame; in
an earlier run the last row gave 667 µs.

Two facts come out of this:

1. Presenting a frame through `CAMetalLayer` costs 667 to 700 µs of CPU even without drawing
   anything. The whole of Aratu, with signals, layout, text and two draw calls, adds up to 750 µs:
   50 to 83 µs above that floor.
2. A `CALayer` app sends no commands to the GPU; the one that draws for it is the WindowServer,
   which was going to composite the screen anyway. That is why AppKit sits below the floor of anyone
   who uses Metal.

As long as Aratu submits one command buffer per frame, it does not beat a native-layer app on
process CPU on a screen where little changes. The path to winning is in ADR-0009.

## Caveats

- AppKit's display link and winit's loop are not the same mechanism; Aratu's frame pacing still
  depends on blocking in `nextDrawable`.
- AppKit's main-thread work is measured up to a run loop observer that runs after the Core Animation
  commit, which includes the cost of encoding the transaction.
- **Aratu's bar had zero height in this measurement.** The grid does not fit in the window, and
  flexbox shrank the 10-point bar until it vanished; AppKit drew it. Fixed afterwards
  (`fix(ui): keep sizes on overflow`). It is one quad fewer out of 183 or 1,803; it was not measured
  again.
- A single machine, on battery. It still has to be measured on the iPhone.
