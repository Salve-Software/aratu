# ADR-0036: Coasting told ahead

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.0

---

## Context

After the finger lets go, a list goes on for two to four seconds. The app woke on every refresh of
the display to move one layer (ADR-0012): 31 ms of process CPU a second in `examples/feed`, most of
it to wake, commit and go back to sleep. When something held the main thread, the list stopped with
it. `UIScrollView` and `RecyclerView` work the same way.

Nothing is decided on those frames. The speed at the release, the friction and the edges say all of
the way. Animations that only move already go to the scene as tracks, which Core Animation plays by
itself (ADR-0034). Lists were left out because they mount rows as they go.

## Decision

**A glide is worked out to its end when it starts.** The host runs the physics it would run on each
frame, 120 steps to a second, until the element rests: friction or Android's curve, then the elastic
edge. Where it is at each step goes to the scene as a track, for its layers, those of the panes
inside it and its scroll indicator. Working out three seconds takes about 40 µs.

**The app wakes for rows, not for frames.** Each time it mounts the rows of the next 100 ms, and
asks to be woken 50 ms before the first one missing. The rows of the first 100 ms are mounted in the
frame that starts the glide.

**What reads the position decides.** A position tied with `.position(signal)` and read by nothing,
or only by elements' motion, as a header that moves with the list, is told along. If a text, a memo
or an effect reads it, the glide stays on frames. So does a list that learns the heights of its rows
as it mounts them (ADR-0022), since they move what comes after.

**A change takes it back**, as with animations. The element's physics starts over from what it was
at the release and runs up to now. A finger that goes down stops it there. A row that brings layers
of its own makes the scene be told again, in the same frame. After any other change, two frames go
by one at a time before it is told again, and nothing is told while a finger moves something.

**The adaptive backend asks how far apart frames are.** Many changes 40 ms or more after the last
frame are not a reason to go to Metal.

`fling(position, speed)` throws a scroll element from code.

## Alternatives Considered

- **One track for each stretch of rows.** It would tell the scene only what is mounted. An app that
  is late for the next stretch would stop the list in the middle of the way, instead of showing it
  bare for a moment.
- **More rows ahead, so that the app may be late for longer.** A viewport ahead costs a viewport of
  rows and text for every list that moves. With 100 ms, a fling at 12,000 points a second holds 22
  rows in place of 10.
- **A track that starts one frame later**, in case the compositor is ahead of what an app draws. In
  the iOS 27.0 simulator a square moved by an animation and one moved on every frame were 1.4 ms
  apart in the median, out of 493 recorded frames, so nothing is needed.
- **`UIScrollView` and `CAScrollLayer`.** Both coast in the app's process, on its main thread.

## Consequences

MacBook M4, macOS 26.6.2, `--release`, `examples/feed --auto --fling 6000` for 8 s, which throws the
feed and lets it rest, three interleaved runs of `bench/coast.py`. The frames column reads the
position in an effect:

| Measure | On frames | Told ahead |
| --- | ---: | ---: |
| Process CPU, ms a second | 31.1 (29.9 to 31.2) | 5.0 (2.5 to 5.0) |
| Peak memory, MB | 22 (21 to 22) | 23 (22 to 23) |

| Release, points a second | Wakes | Frames at 120 Hz | Most rows mounted |
| ---: | ---: | ---: | ---: |
| 1,000 | 2 | 277 | 14 |
| 3,000 | 4 | 342 | 15 |
| 6,000 | 7 | 384 | 18 |
| 12,000 | 11 | 425 | 22 |

The list goes on while the app is busy. If the app is late by more than 50 ms the list shows bare
rows until it is back, where one that waits for its app would have stopped.

In 577 frames of six flings recorded on the iOS 27.0 simulator no row was missing. The first version
mounted the rows ahead one frame after the release: one recorded frame showed 455 points of nothing,
and a test now asks for them from the first moment.

On Android the app still draws every frame of a glide: six flings of the inbox took 2.23 (1.94 to
2.30) s of process CPU on the emulator against 1.96 (1.87 to 2.21) before. The rows come ahead there
too, one or two on each frame. A render thread is what would bring the rest.

While an element glides, assistive technologies are told where things will be at the end.

## References

- [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md),
  [ADR-0022](adr-0022-measured-list-heights.md),
  [ADR-0034](adr-0034-animations-baked-into-the-scene.md)
- `crates/aratu-ui/src/host/glide.rs`, `crates/aratu-ui/src/host/baking.rs`, `bench/coast.py`
