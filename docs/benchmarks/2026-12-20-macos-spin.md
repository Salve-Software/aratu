# Every tile turning against AppKit layers, on macOS

**Date:** 2026-12-20. **Raw data:** `bench/results/2026-12-20-2053-spin/`.

The `tiles` screen with every tile turning and pulsing on every frame: the angle is
`1.5 t + 0.07 i` radians and the scale `0.85 + 0.15 sin(2 t + 0.13 i)` for tile `i` at `t`
seconds. Aratu's side is `examples/tiles --auto --spin`: each tile has a reactive `rotation` and
`scale` that read one clock signal set on every frame. The native side is
`bench/macos/appkit-tiles --spin`: one `CALayer` per tile, given a `CGAffineTransform` on every
display link tick inside a transaction without actions.

A signal, not a verdict: one Mac, no phone.

## Conditions

- **date:** 2026-12-20 20:53 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** AC Power
- **commit:** e589f66
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **runs repeated after a disturbance:** 0
- **frames per run:** 600
- **repetitions:** 3, in forward and reverse order, after one warm-up run per arm; the table
  shows the median
- **display:** 120 Hz; a 432 x 900 point window
- **command:** `python3 bench/run.py --suite spin --reps 3`
- **arms:** `aratu` is the adaptive default: compositor layers at 180 tiles, Metal through a
  surface at 1,800, where more than 256 layers move per frame; `aratu-metal` forces
  `CAMetalLayer`; `appkit-tiles` is the native arm

## Results

### 180 tiles, all turning

| Measure | aratu | aratu-metal | appkit-tiles |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 121 | 134 | 152 |
| Frames per second | 119.2 | 119.3 | 119.9 |
| Frame interval p99, ms | 8.56 | 9.40 | 8.80 |
| Late frames | 2 | 1 | 1 |
| Main-thread work p50, µs | 683 | 393 | 366 |
| Main-thread work p99, µs | 1299 | 698 | 852 |
| Process CPU, s | 0.62 | 0.91 | 0.42 |
| WindowServer CPU, s | 2.53 | 2.43 | 2.54 |
| Peak memory, MB | 20 | 91 | 17 |

### 1,800 tiles, all turning

| Measure | aratu | aratu-metal | appkit-tiles |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 138 | 146 | 156 |
| Frames per second | 118.1 | 119.0 | 119.9 |
| Frame interval p99, ms | 8.90 | 9.39 | 8.60 |
| Late frames | 2 | 2 | 1 |
| Main-thread work p50, µs | 1142 | 1151 | 2098 |
| Main-thread work p99, µs | 3098 | 3119 | 3235 |
| Process CPU, s | 1.46 | 1.56 | 1.38 |
| WindowServer CPU, s | 2.54 | 2.44 | 2.92 |
| Peak memory, MB | 123 | 105 | 20 |

## Where Aratu loses

- **180 tiles, CPU.** 0.62 s against 0.42 s. On compositor layers each turned tile is a
  container and a quad layer, two nodes where AppKit has one; the same nesting in the AppKit
  arm costs it 39% more main-thread work (378 to 525 µs p50). The rest is Aratu's own frame:
  about 150 µs of effects and pane placement before Core Animation sees anything.
- **1,800 tiles, CPU and memory.** 1.46 s against 1.38 s, and 123 MB against 20 MB. The
  scene moves to Metal, whose first command buffer costs about 56 MB
  ([memory floor](2026-12-20-metal-memory-floor.md)), and Metal presents with a fixed cost per
  frame outside the main thread ([surface](2026-12-20-macos-surface.md)).

Where it wins: at 1,800 tiles the main thread works about half as long as AppKit's at the median
and less at p99, and WindowServer spends 13% less.

## What was measured on the way

Each change was measured before it was kept; the suite above ran after all of them.

| Change | Measure | Before | After |
| --- | --- | ---: | ---: |
| A store's GPU columns start at 16 slots, not 1,024 | peak memory, 1,800 tiles on Metal | 162 MB | 105 MB |
| Bind only the encoder state that differs from the draw before | CPU per frame, 1,800 tiles on Metal | 2,546 µs | 2,467 µs |
| One Core Animation property per moved layer, clippers only for layers that clip | CPU per frame, 180 tiles on layers | 1,239 µs | 1,025 µs |
| The same | main-thread work p99, 180 tiles on layers | 1,737 µs | 1,307 µs |
| One effect for an element's offset, opacity, scale and rotation | effects per frame, 1,800 elements, idle between frames | 926 µs | 692 µs |
| Rows, keyed children and regions boxed; a pane's first layer inline | placing panes, 1,800 elements, idle between frames | 680 µs | 415 µs |

The first three rows are `bench/ab.py` medians of 3 interleaved runs; the last two are medians of
5 runs of `measure_spinning_elements` in `crates/aratu-ui/src/transform_tests.rs`, which reports
each stage both in a tight loop and with 7 ms of sleep between frames. The two differ by up to 25
times for placement (27 against 680 µs before the change): between frames at 120 Hz the caches
go cold, so the memory a frame touches matters more than the instructions it runs.

`CATransform3D` and `CGAffineTransform` cost the same on the layer path; counting moved layers
in the adaptive backend took 1,800 tiles from 2.8 ms of main-thread work on layers to 1.4 ms on
Metal.
