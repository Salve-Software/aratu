# ADR-0009: Presenting through the System Compositor's Layers

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 2.4

---

## Context

**Current Situation:**
The Metal backend (ADR-0005) draws the whole screen into a `CAMetalLayer`. Every frame in which
anything changes submits a command buffer to the GPU and presents a drawable.

**Problem:**
In the `tiles` scenario with 180 tiles (`docs/benchmarks/2026-12-19-macos-tiles.md`, MacBook M4,
macOS 26.6.2, 120 Hz, `--release`), Aratu does less work than AppKit on the main thread (245 against
400 µs per frame) and still spends more process CPU:

| Process CPU per frame   | user   | kernel | total  |
| ----------------------- | -----: | -----: | -----: |
| aratu (Metal)           | 450 µs | 300 µs | 750 µs |
| appkit-tiles (CALayers) | 433 µs | 90 µs  | 525 µs |

A minimal Swift program (`python3 bench/floor.py`) shows that the difference is the price of
presenting through Metal, not what Aratu does before that:

| What the program does per frame                             | total  |
| ----------------------------------------------------------- | -----: |
| nothing, only receives the display link                     | 133 µs |
| changes the color of one `CALayer`                          | 283 µs |
| one Metal render pass into a texture, without presenting    | 433 µs |
| the same, and the texture becomes the `contents` of a layer | 517 µs |
| the same, presented through `CAMetalLayer`                  | 700 µs |

All of Aratu sits 50 µs above the last row. There is nothing to trim in the framework that would
take it from 750 to less than 525: submitting a command buffer already costs 300 µs on top of the
display link, and presenting it through the `CAMetalLayer` another 267. A `CALayer` app pays neither
of the two, because the one that draws on its behalf is the WindowServer.

**Requirements:**

- Process CPU lower than that of `appkit-tiles` in `tiles` with 180 tiles
- Scrolling and transform animation without sending a command to the GPU every frame
- Keep what is already won: main-thread work and scenes of 10,000 and 100,000 quads
- The conformance tests still hold for what is drawn on the GPU

---

## Decision

Four steps were proposed, each to be measured before the next. Steps 1 to 3 are done, the last two
in a different shape than proposed; step 4 was not needed.

1. **Present through an `IOSurface` as the `contents` of a `CALayer`**, in place of the
   `CAMetalLayer`. Aratu draws into a texture created over the surface, waits for the command buffer
   to be scheduled (`waitUntilScheduled`) and swaps the `contents` inside a `CATransaction`. Three
   surfaces, picking one that the compositor is not using (`IOSurfaceIsInUse`). The measured floor
   drops from 700 to 517 µs.
2. **One system layer per scene layer.** Each `Layer` of `aratu-scene` becomes a `CALayer` with its
   own surface, redrawn only when its content changes. Offset, scale and opacity become properties
   of the `CALayer`: scrolling then costs what changing a property costs (283 µs at the floor), with
   no render pass.
3. **Small change without the GPU.** A lone quad that changes every frame, such as a tile that
   changes color, is promoted to a `CALayer` of its own with color and radius. It only goes in if
   the first two steps are not enough.
4. **Small damage rasterized on the CPU.** Added after measuring step 1: writing pixels into the
   surface from the CPU and swapping the `contents` costs 249 µs per frame in a minimal program,
   against 506 to 520 µs with a render pass. A frame that only repaints a few rectangles would not
   need the GPU.

All of these ideas are to be tried and measured.

### Result of step 1

Implemented in `crates/aratu-metal/src/surface.rs` and the default on macOS since 2026-12-20
(`Backend::Surface`; iOS stays on the `CAMetalLayer` until it is tested there). Frame pacing comes
from a display link (`FrameClock`), because without `nextDrawable` nothing else waits for vsync.
Measurements in `docs/benchmarks/2026-12-20-macos-surface.md`; `tiles` with 180 tiles, median of 5
interleaved runs, MacBook M4 on AC power:

| Measure               | CAMetalLayer | surface | appkit-tiles |
| --------------------- | -----------: | ------: | -----------: |
| Process CPU per frame | 875 µs       | 702 µs  | 517 µs       |
| Main-thread work p50  | 243 µs       | 226 µs  | 418 µs       |
| Frame interval p99    | 8.93 ms      | 8.46 ms | 8.37 ms      |
| Peak memory           | 89 MB        | 95 MB   | 17 MB        |

In the two suites, process CPU dropped in all eight cases and Aratu now beats AppKit in six of them;
it still loses on the two small screens in which almost nothing changes.

Three details that the implementation had to get right:

- **Explicit transaction.** winit draws after Core Animation's commit observer. With an implicit
  transaction the `contents` only went to the compositor on the next cycle: there was no free
  surface left and the app dropped to 80 fps.
- **Delivery in the scheduled handler.** Waiting for the GPU on the main thread
  (`waitUntilScheduled`) cost 250 µs of wall-clock time per frame. Swapping the `contents` in the
  handler that Metal calls when it schedules took main-thread work from 472 to 226 µs, for some
  60 µs more CPU.
- **Surfaces tagged as sRGB.** Without the profile, the compositor shows the values directly in the
  display's space (P3) and the colors come out more saturated than those of the `CAMetalLayer`.

### Result of steps 2 and 3

Both ended up as one mechanism instead of two. `LayerTree` (`crates/aratu-metal/src/layers.rs`)
shows the whole scene as Core Animation layers, with no surface and no Metal device:

- one node per quad, with fill, corner radius and border as layer properties
- one node per run of text on a line, which shows its part of a page with `contentsRect` (until
  version 1.4 one per glyph; ADR-0035)
- each scene layer's offset as the position of a container, so panning is one property change
- nodes of quads and pictures in groups of 16, because the compositor's commit grows with the
  siblings of what changed

It passes the same twelve pixel cases of the conformance suite as the Metal backends, rendered
offscreen by `CARenderer`.

A layer tree does not scale: with a thousand nodes changing per frame it costs more than one render
pass. `AdaptiveBackend` picks per scene, and is the macOS default. It stays on layers up to 4,096
nodes, with eight glyphs to a node, and 256 changes per frame, moves to the surface backend after 4
busy frames, returns after 30 quiet ones, and frees Metal 600 frames later. Metal is only created
when first needed.

Measured in `docs/benchmarks/2026-12-20-macos-adaptive.md`, median of interleaved runs, CPU per
frame:

| Scenario                              | layers | surface | native |
| ------------------------------------- | -----: | ------: | -----: |
| `tiles`, 180 tiles                    | 395 µs | 654 µs  | 468 µs |
| `tiles`, 1,800 tiles                  | 625 µs | 882 µs  | 765 µs |
| `rects`, 1,000 quads panning          | 298 µs | 723 µs  | 421 µs |
| `rects`, 1,000 quads moving per frame | 863 µs | 609 µs  | 808 µs |

In both suites the adaptive backend is ahead of AppKit on process CPU, main-thread work and time
to first frame in all eight cases. Peak memory on the small scenes went from 96-124 MB to 19-32 MB
(AppKit: 17-18 MB).

### The switch to Metal does not stall the frame

Creating Metal lazily put the device, the shader library and the pipelines inside the frame that
switched: 2.4 to 5.4 ms on the main thread, of which 0.3 ms are the surfaces themselves. They are
now made on another thread once the scene has been busy for 2 frames, 2 frames ahead of the switch.
If they are not ready by then, the scene stays on layers one more frame instead of waiting. A scene
too large for layers still waits: nothing else can draw it.

`rects`, 1,000 quads all moving, 240 frames, 8 interleaved runs, longest frame of the run
(main-thread work):

|                 | min      | median   | max      |
| --------------- | -------: | -------: | -------: |
| created inline  | 2,996 µs | 5,729 µs | 7,427 µs |
| warmed up       | 867 µs   | 962 µs   | 1,141 µs |

The median and the 99th percentile of the frame work did not move (141 and 286 µs against 143 and
297 µs). The cost: a scene that is busy for 2 or 3 frames and calms down holds the unused device
and pipelines for the next 600 frames, 0.7 MB of footprint (17.6 to 18.3 MB).

On the iOS simulator the same inline setup took 1.5 s with 10,000 quads at the first frame. That
case is not covered by the warm-up, and the simulator is not a device.

### Metal goes once the scene rests (version 1.6)

What the GPU's driver holds for a process, some 56 MB, comes with its first frame and goes with its
last command queue. A scene that was busy for a moment and then stood still kept it, and three
surfaces, for as long as no frame came: frames were what was counted.

The shell now tells the renderer a second after the last frame. A scene small enough goes back to
layers with one more frame, and a second later Metal goes, with all it held. A scene too large for
layers keeps the surface it shows and lets go of the others. Surfaces are made as frames ask for
them, up to three, so a frame alone has one.

The first pass of a process takes over 10 ms. The thread that makes the pipelines draws nothing with
each of them, 16 pixels wide, and waits for it, so the first frame on Metal is not that late.

Footprint of a process with a view of 2,000 by 1,500 pixels, whose surfaces take 12 MB each, at 8 ms
a frame (`crates/aratu-metal/tests/rest.rs`, M4, macOS 26.6.2, `--release`), MB:

| | 1,000 boxes | 10,000 boxes |
| --- | ---: | ---: |
| On layers, before any of it | 7 | |
| All of them moving, on Metal | 92 | 94 |
| At rest | 11 | 82 |

The next time it is busy, Metal is made on that thread again, in some 16 ms, while layers go on.

### Nothing is copied on the GPU (version 1.7)

The driver makes its 40 MB of regions once for render passes and once more for copies and compute
(`docs/benchmarks/2026-12-22-metal-memory.md`). A frame that began while the one before was on the
GPU wrote its columns through a copy encoder, and so held 50 MB more from then on, or far more with
frames that overlap for long.

Memory is shared with the GPU, so the CPU can do it. A buffer of columns that a frame in flight
reads is swapped for a spare copy, which first receives the pages of 4 KB written since it was last
in use. The copies are cached memory: write-combined memory is six times slower to read. A spare
goes after 240 frames without need.

A surface also counts as busy until the frame drawn into it is done. The system does not say so: a
surface that only the GPU uses is not "in use". Frames piled up behind a slow GPU, and one could
draw over the surface on the screen.

### Boxes become layers as they come in sight (version 1.8)

A plain page made a layer for each of its boxes, however far down, and a new `CALayer` costs some 18
µs by the end of its first commit. Text and pictures were already left out of the scene there
(ADR-0040), but boxes are not, since a draw call takes thousands of them for nothing.

Nodes are in groups of 16. A group is made when one of its boxes is in sight, or an eighth of a
screen from it, in the commit that brings it there, so nothing shows late. For a layer on a track,
that is all that its way goes past. What is up to four screens away is made in the frames that
follow, nearest first, eight groups in each frame that has little else to do, which takes 1 to 2 ms.
A fling then finds most of its way made. `WindowRenderer::wants_frame` asks for those frames.

xplat-benchmarks in the iOS 27.0 simulator, size L, ms. Runs one after the other, with text shown as
images in both (ADR-0035):

| | Work of the frame that mounts it, before | after | Mount, before | after |
| --- | ---: | ---: | ---: | ---: |
| A plain page that scrolls | 24.0 | 14.2 | 24.1 | 16.7 |
| Cards with shadows and gradients | 6.2 | 3.1 | 16.2 | 16.7 |

The policy counted all the boxes of the scene, so a plain page of more than 4,096 went to Metal
until version 2.0.

### Step 4 was not built

Rasterizing small damage on the CPU would reach about the same floor as the layer tree (249 µs
against 300 to 376 µs in the minimal program) but needs a second rasterizer matching the GPU pixel
for pixel, damage tracking in the scene, and repainting the damage of the last two or three frames
into each surface. The layer tree covers the same scenes without any of that.

### New layers are hung when they are done (version 1.9)

Core Animation takes note of each change of a layer that is on the screen. A group is made on its
own, with its boxes placed and styled, and goes into the tree at the end of the sync. A property
that stays as it was, or as a new layer has it, is not set.

128 boxes in groups of 16, in a window that nobody sees, from the first call to the end of the
commit, medians in turns: 0.64 ms before and 0.53 after in a loop, and 0.67 and 0.53 after 80 ms of
rest (MacBook M4, macOS 26.6.2).

### What is far from the screen is not in Core Animation (version 2.0)

A card that is turned or faded is a layer of the scene, and what follows it in the flow is another
(ADR-0024). Each made five layers of Core Animation, 40 screens down the page as well, and one that
the scene reused kept the nodes of all it had held. A page of 600 cards had 2,018 of them for the
six cards on the screen. It has 105 now:

- **A layer of the scene has nodes while something of it is within an eighth of a screen from
  sight.** Those up to a screen away are made in the frames that follow, as groups of boxes are. It
  lets go of them five screens away. Out of sight, its changes are forgotten, and it comes back as
  it is then.
- **Boxes five screens behind are let go**, a group at a time.
- **An emptied layer keeps its nodes, hidden, until the app rests**, as what comes next often takes
  its place.
- **The policy counts the boxes within a screen of what is in sight.** A page is as large as its
  densest part, so a long one stays on layers.

The work of the frame that mounts a screen, in the iOS 27.0 simulator, in CPU cycles written as ms
at 4.4 GHz, since the clock of an M4 varies more than the versions do. Medians of 14 each, in turns:

| | Size M, before | after | Size L, before | after |
| --- | ---: | ---: | ---: | ---: |
| A plain page that scrolls | 5.2 | 2.0 | 10.7 | 4.8 |
| Cards with shadows and gradients | 3.4 | 2.1 | 8.3 | 4.3 |
| Tiles that wrap | 2.6 | 1.8 | 7.1 | 6.6 |

A page of 20,000 boxes scrolled for 200 frames adds 2 MB to a process (`tests/rest.rs`). On Metal
10,000 boxes take some 80.

### Little takes no groups, and one box no container (version 2.1)

A tile that turned was three layers of Core Animation, where AppKit has one: a container that moves,
a group and the box. A card had a group for its boxes, one for its pictures and one for its texts.

- **A box alone in its layer is its own container.** Its corner goes into the position, the
  transform and the tracks of the container. When something else comes into the layer, the box stays
  as it is, a new container takes its place, and it becomes the first node inside.
- **The first 16 boxes, pictures and texts of a layer hang on its container.** There are groups for
  what comes after, which is where they save the walk past the others.

What a change costs, in thousands of CPU cycles for each layer, setter and commit together. A
program changes one property of 180 layers in every frame (MacBook M4, macOS 26.6.2, on the
efficiency cores):

| `position` | `bounds` | `opacity` | `zPosition` | `contentsRect` | `transform` | `cornerRadius` | `backgroundColor` |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1.6 | 2.0 | 2.3 | 2.8 | 3.3 | 3.9 to 4.4 | 8.0 | 8.8 |

A new look converts the colors of the fill, the border and the shadow again. A layer that knows of
no border and no shadow, or whose colors are in the color space of the window, saves a tenth of it,
which was not worth a special case.

| | Before | After |
| --- | ---: | ---: |
| 180 tiles that turn, main thread in a frame | 520 µs | 435 µs |
| 60 new cards of two boxes, a picture and two texts, to the end of the commit | 3.9 ms | 3.6 ms |
| The same, instructions | 33.2 M | 27.5 M |
| Layers of Core Animation in `examples/cards` | 403 | 275 |
| Layers of Core Animation in `examples/gallery` | 170 | 120 |

AppKit takes 306 µs for the tiles. The rest of the difference is in the effects and the placing of
panes, before Core Animation sees anything (`docs/benchmarks/2026-12-24-macos-suites.md`).

### Layers have an order and no depth (version 2.2)

Each layer of the scene had its place in the order as its `zPosition`, so that one could go between
two others without a change in the list of the sublayers. Core Animation sends a layer that only
moved in a short form, but not when it has a depth other than 0.

The list of the sublayers has the order of the scene now. A layer that is new, or that is no longer
where the scene has it, is inserted above the one below it, and the others are left alone. Only what
is over a native view has a depth, because AppKit and UIKit put the layers of their views in that
list too.

180 elements that an app moves in every frame, `position` only (MacBook M4, `--release`, medians of
3 runs on the efficiency cores):

| | With depths | In order |
| --- | ---: | ---: |
| Commit, thousands of instructions | 782 | 328 |
| Commit, thousands of cycles | 525 | 231 |
| Main thread in a frame | 332 µs | 227 µs |

What turns or changes its size takes the long form in any case.

### What only moves is not looked at (version 2.3)

Each frame went through all that a layer may need: whether it is still near, whether some of its
boxes came near, its corners, its order, its text. Most layers have nothing of that to do in most
frames.

A layer that was looked at and had nothing to do keeps how far it may go until that can change: until
it is five screens away and, for one with boxes that are not made yet, an eighth of a screen from
where the last ones were. Up to there, a frame compares its placement with the one before and moves
it. One that stays where it is, also an empty one, takes the comparison alone. New content, another
clip or transform, a track or a screen of another size have it looked at again.

What a frame takes, in thousands of instructions, with an app built to be shipped (MacBook M4, macOS
26.6.2, `bench/frames`):

| | Before | After |
| --- | ---: | ---: |
| 100 cards move on springs | 284.5 | 228.6 |
| 10 cards move on springs | 31.7 | 26.3 |
| A map with 100 marks moves | 276.2 | 250.9 |
| A finger goes over a chart of 100 points | 17.4 | 15.9 |
| A page of 20 cards scrolls | 15.1 | 14.7 |
| Nothing happens | 2.8 | 2.1 |

A frame that writes new boxes, text or colors takes the 0.1 to 0.3 thousand of the check more. A test
makes the same random changes in two scenes, looks at every layer of one of them in each frame, and
compares all that Core Animation has of both.

### Apps stay on layers, so Metal has no thread (version 2.4)

On layers, an animation that was told ahead and a list that coasts go on while the app is busy (ADR-0034,
ADR-0036). On Metal both wait for the thread of the app, as nothing else draws there. Android has a
thread for that (ADR-0037). Before one was made here, the choice above was counted for each frame of a
headless app, in all tests of 19 examples, the samples of `aratu docs` among them. Nine in ten of those
frames are of the explorer, which uses an app on phones of several sizes.

| | Most in a frame | Goes to Metal |
| --- | ---: | ---: |
| Nodes within a screen of sight | 440 | above 4,096 |
| Changes | 1,534 | above 256, in four frames in a row |

Of 376,139 frames, 976 would have been on Metal, and none of them in the hands of a user. The explorer
begins by setting the size of a phone, its bars, its letters and its colors one after the other, each in a
frame of its own, and all that is written is placed again in each: 938 frames after 39 such starts. The
other 38 are of a test in which messages come as fast as they can. Flings through a feed of 10,000 posts
and through an article of 200 parts, counted apart, stayed on layers.

So a thread would serve no app that we know. Metal is for what is no page: thousands of boxes that all
move, as in `examples/rects`. Whoever makes that does well to keep the work of the app short.

---

## Alternatives Considered

- **Unretained command buffer** (`commandBufferWithUnretainedReferences`). The minimal program
  promised 64 µs per frame. In Aratu it gave 710 against 688 µs presenting through a surface and 795
  against 876 µs through `CAMetalLayer`, with overlapping ranges and opposite directions. Since it
  forces waiting for the GPU before replacing any buffer, it did not go in.
- **Swapping the `contents` without waiting for the GPU.** Same CPU as the other two ways (500 µs in
  the minimal program). Rejected: under load the compositor can read the surface before the frame is
  scheduled and show the image from three frames ago.
- **`CAMetalDisplayLink`.** 664 against 698 µs in the minimal program: it improves little and stays
  above the surface (506 to 520 µs).
- **Letting the set of surfaces grow.** It kept a fourth one forever after the burst of frames at
  startup, 15 MB in the `rects` window. Three are enough for 119 fps.
- **Staying on the `CAMetalLayer` and reducing the cost of encoding.** Aratu is 50 µs above the
  700 µs floor; zeroing that difference still leaves it 175 µs behind AppKit.
- **A `CALayer`-only backend, one per quad.** That is the `appkit-layers` arm: with 100,000 quads in
  motion it takes 7,470 µs per frame on the main thread, against 147 µs for Aratu. It suits the few
  promoted elements of step 3, not the scene.
- **Rasterizing on the CPU the regions that change**, straight into the surface. It sends no command
  to the GPU, but it means two rasterizers that have to give the same pixel. It stays as a fallback
  if step 3 does not cover text that changes every frame.
- **Accepting the difference.** Rejected: a screen in which little changes per frame is the common
  case of an app, and it is where we lose today.

---

## Consequences

**Positive:**

- The CPU of a small frame now depends on how many nodes changed, not on there being a frame
- Panning a scene layer is one property change, with no render pass
- A small app never creates a Metal device: 19 to 32 MB instead of 96 to 124 MB
- An app that gets busy and calms down gives the Metal memory back

**Negative:**

- **More `unsafe` code and more platform API** (`IOSurface`, `CATransaction`) in `aratu-metal`.
  Mitigation: it remains the only crate with `unsafe`.
- **Two ways of drawing the same scene on one platform**, which must give the same pixels. The
  conformance suite checks both, but only at the points it samples.
- **The thresholds are calibrated, not derived**: 4,096 nodes and 256 changes per frame come from
  these scenarios on one machine.
- **Switching to Metal for the first time stalls a frame** while the device and pipelines are
  created.
- **Memory.** Measured: 5 to 6 MB more in the `tiles` window (864 x 1800) and 12 to 18 MB in the
  `rects` one (2400 x 1600), the size of one surface. With two, the next frame would find the
  previous one still in use by the compositor, which lets go of it some 3 ms after the frame starts.
  One surface per scene layer (step 2) multiplies that. No mitigation defined.
- **A frame with no free surface is skipped**, where `nextDrawable` used to wait. With the
  compositor running late, frame pacing drops in steps of one frame.
- **Without a display link there is no frame pacing.** On macOS earlier than 14 the shell falls back
  to the `CAMetalLayer`.
- **Metal's thread touches a `CALayer`.** It is allowed inside an explicit transaction, but it is
  one more point of concurrency in a crate with `unsafe`.
- **Content and transform can arrive in different frames** if they are not committed together, and
  two layers can tear against each other. Mitigation: one `CATransaction` per frame, after the
  `waitUntilScheduled`.
- **The pixel tests see the compositor only through `CARenderer`**, offscreen. What the window
  server does with a surface or a layer on a real display only shows up in a screenshot.
- **Android needs a design of its own** (`SurfaceControl`). There, native also sends to the GPU on
  every frame that changes, so the disadvantage may not even exist; it remains to be measured.

---

## Prior Art

- [Dramatically reduced power usage in Firefox 70 on macOS with Core
  Animation](https://mozillagfx.wordpress.com/2019/10/22/dramatically-reduced-power-usage-in-firefox-70-on-macos-with-core-animation/),
  by Markus Stange: an `IOSurface` as the contents of a `CALayer`. It started from the same problem,
  a window that was composited whole for each small change.

---

## References

- `docs/benchmarks/2026-12-19-macos-tiles.md`, `docs/benchmarks/2026-12-20-macos-surface.md`,
  `docs/benchmarks/2026-12-20-macos-adaptive.md`, `docs/benchmarks/2026-12-22-metal-memory.md`
- `bench/floor.py`, `bench/ab.py`, `bench/macos/present-floor/`
- ADR-0005, ADR-0008, ADR-0016
