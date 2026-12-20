# Aratu with the Metal backend against AppKit on macOS: `rects` scenario

**Date:** 2026-12-19. **Raw data:** `bench/results/2026-12-19-2254/`.

Second round, after the Metal backend (ADR-0005). It is still a signal, not a verdict: it is a Mac,
the build is `--release`, there were two repetitions and the laptop was on battery. The arms and the
method are those of `2026-12-19-macos-rects.md`, plus one: `aratu-wgpu` is the same example with
`--backend wgpu`.

## Conditions

- **date:** 2026-12-19 22:54 -0300
- **machine:** Apple M4
- **model:** Mac16,1
- **os:** macOS 26.6.2
- **power:** Battery Power
- **commit:** ec5db40
- **rustc:** rustc 1.95.0 (59807616e 2026-04-14)
- **swiftc:** Apple Swift version 6.4 (swiftlang-6.4.0.34.1 clang-2100.3.34.1)
- **display:** 120 Hz, window of 1200 x 800 points (2400 x 1600 pixels)
- **run:** 600 frames, 2 repetitions in forward and reverse order; the tables show the median
- **command:** `python3 bench/run.py`

## Results

### `pan`, 1,000 quads (none moving per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 264 | 158 | 279 |
| Frames per second | 118.7 | 119.6 | 120.0 |
| Frame interval p99, ms | 9.00 | 9.01 | 8.36 |
| Late frames | 2 | 1 | 1 |
| Main-thread work p50, µs | 127 | 392 | 285 |
| Main-thread work p99, µs | 218 | 585 | 468 |
| Process CPU, s | 0.52 | 0.84 | 0.33 |
| WindowServer CPU, s | 2.38 | 2.36 | 2.35 |
| Peak memory, MB | 109 | 175 | 17 |

### `pan`, 10,000 quads (none moving per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 108 | 136 | 152 |
| Frames per second | 119.2 | 119.5 | 119.2 |
| Frame interval p99, ms | 9.09 | 9.05 | 8.46 |
| Late frames | 2 | 1 | 2 |
| Main-thread work p50, µs | 126 | 389 | 1899 |
| Main-thread work p99, µs | 211 | 635 | 2444 |
| Process CPU, s | 0.50 | 0.85 | 1.25 |
| WindowServer CPU, s | 2.35 | 2.33 | 3.38 |
| Peak memory, MB | 110 | 171 | 27 |

### `pan`, 100,000 quads (none moving per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 124 | 153 | 669 |
| Frames per second | 118.9 | 119.5 | 116.9 |
| Frame interval p99, ms | 9.03 | 9.16 | 11.43 |
| Late frames | 3 | 2 | 6 |
| Main-thread work p50, µs | 129 | 408 | 6607 |
| Main-thread work p99, µs | 211 | 628 | 8305 |
| Process CPU, s | 0.52 | 0.90 | 4.71 |
| WindowServer CPU, s | 2.42 | 2.35 | 6.96 |
| Peak memory, MB | 119 | 182 | 148 |

### `churn`, 1,000 quads (1,000 moving per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 104 | 148 | 138 |
| Frames per second | 119.3 | 119.4 | 119.9 |
| Frame interval p99, ms | 9.07 | 9.11 | 8.36 |
| Late frames | 2 | 2 | 2 |
| Main-thread work p50, µs | 143 | 438 | 997 |
| Main-thread work p99, µs | 251 | 729 | 1212 |
| Process CPU, s | 0.50 | 0.90 | 0.64 |
| WindowServer CPU, s | 2.33 | 2.35 | 2.61 |
| Peak memory, MB | 109 | 175 | 17 |

### `churn`, 10,000 quads (1,000 moving per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 103 | 140 | 158 |
| Frames per second | 119.4 | 119.5 | 119.7 |
| Frame interval p99, ms | 9.06 | 9.06 | 8.53 |
| Late frames | 1 | 1 | 2 |
| Main-thread work p50, µs | 144 | 475 | 2393 |
| Main-thread work p99, µs | 258 | 764 | 3108 |
| Process CPU, s | 0.51 | 0.91 | 1.51 |
| WindowServer CPU, s | 2.37 | 2.33 | 3.83 |
| Peak memory, MB | 110 | 176 | 26 |

### `churn`, 100,000 quads (1,000 moving per frame)

| Measure | aratu | aratu-wgpu | appkit-layers |
| --- | ---: | ---: | ---: |
| Time to first frame, ms | 117 | 159 | 597 |
| Frames per second | 118.9 | 119.1 | 108.1 |
| Frame interval p99, ms | 9.07 | 8.99 | 20.23 |
| Late frames | 2 | 2 | 48 |
| Main-thread work p50, µs | 147 | 484 | 7470 |
| Main-thread work p99, µs | 242 | 761 | 17847 |
| Process CPU, s | 0.53 | 0.94 | 5.38 |
| WindowServer CPU, s | 2.42 | 2.38 | 7.98 |
| Peak memory, MB | 119 | 185 | 148 |

## Reading

**The Metal backend against wgpu, with 1,000 quads:** main-thread work from 392 µs to 127 µs,
process CPU from 0.84 s to 0.52 s, memory from 175 MB to 109 MB.

**Against AppKit, Aratu now wins on:**

- main-thread work at every size (127 µs versus 285 µs with 1,000 quads; 129 µs versus 6,607 µs
  with 100,000)
- process CPU whenever the quads move: 0.50 s versus 0.64 s in `churn` with 1,000
- everything, including memory, with 100,000 quads

**And still loses on:**

- **Process CPU when the scene only shifts**, with 1,000 quads: 0.52 s versus 0.33 s.
- **Memory** up to 10,000 quads: 109 MB versus 17 MB.
- **Regularity of the frame interval:** p99 of 9.0 ms versus 8.4 ms. Neither of the two drops
  frames; the difference is in the instant at which the loop wakes up.

## CPU per frame, without startup

Running 300 and 2,100 frames and dividing the difference, with 1,000 quads in `pan`:

| Per frame | aratu (Metal) | appkit-layers |
| --------- | ------------: | ------------: |
| user      | 333 µs        | 361 µs        |
| sys       | 294 µs        | 83 µs         |
| total     | 628 µs        | 444 µs        |

User time is already lower than AppKit's. What remains is kernel time: acquiring the drawable,
submitting the command buffer and presenting. Shifting a static scene is Core Animation's best case,
because the app only notifies the compositor and the WindowServer does the drawing.

## The memory floor

A minimal Swift app with a `CAMetalLayer` window of the same size, which only clears the screen,
takes up 101 MB: 49 MB from a GPU driver pool in 2 MB blocks, 30 MB from the two drawables and the
rest from AppKit. The 49 MB pool does not change with the size of the window (measured at 600 x 400
and at 393 x 852). Aratu with Metal takes up 109 MB, that is, it is 8 MB away from the floor of any
app that draws its own window with Metal on this Mac. The CALayers app stays at 15 MB because the
WindowServer is what holds its pixels.

That floor belongs to macOS on this hardware. On iOS it has to be measured on a device.

## A caveat about AppKit's main-thread work

In this round, the observer that closes the measurement of the AppKit arm had order 0 in the run
loop, and Core Animation registers its own with order 2,000,000. If the transaction commit happens
in that observer, and not inside the callback's explicit `CATransaction.commit()`, the number in
AppKit's "Main-thread work" row is underestimated. Process CPU, measured from outside, is not
affected. The arm has already been fixed to run last; the round still has to be repeated.

## What to do

- Measure on iOS, on a device, before any conclusion about memory.
- For scrolling a static scene, evaluate handing the offset to the system compositor instead of
  redrawing: that is what `UIScrollView` does, and it is where native wins.
- A loop driven by the display link, for the frame interval.
