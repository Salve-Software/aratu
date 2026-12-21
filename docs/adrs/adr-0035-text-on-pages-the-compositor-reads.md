# ADR-0035: Text on pages the compositor reads

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.0

---

## Context

On the compositor path (ADR-0009) every glyph was a `CALayer` whose contents was a sheet of glyphs
in their colors (ADR-0031). Opening a message of 460 letters in `examples/mail` took 11 ms of
main-thread work in one frame, over the 8.3 ms there are at 120 Hz: a new `CALayer` costs about 18
µs at its first commit, and a changed one 2 to 4. Transitions between screens no longer needed the
app (ADR-0034), but started late.

What Core Animation charges for text, in a program of 320 layers that changes some on every frame
(M4, macOS 26.6.2):

| Change | Main thread |
| --- | ---: |
| `contentsRect` or `position` | 2 to 4 µs a layer |
| `contents`, to another `IOSurface` | 8 to 15 µs a layer |
| Locking a surface that is on the display | 13 µs, seldom 600 |

A surface costs memory for all of its rows from the moment the compositor shows it, whatever was
written: 16 MB for 4,096 rows of 1,024 texels with 64 written.

## Decision

**A run of text takes one layer.** Glyphs in consecutive slots, in one color, side by side on a line
and no farther apart than a space are put together as one picture, up to 1,280 texels wide. A run
keeps its layer while it starts at the same slot, which is also its depth: later text paints over
earlier text, whichever layer each got. Runs that read the same share a picture.

**Pictures come and go on pages.** A page is an `IOSurface` with a shelf allocator that takes
regions back: holes beside each other join, and empty shelves are cut again to other heights. The
first page has room for the first text and three quarters more, which a scrolling list fills to
about three quarters. Another is opened when none has room. When more is open than three times what
is shown, the emptiest page is copied to the others and closed.

**A free layer waits for text on its own page**, since going to another surface is what costs. New
text goes first to the page with the most free layers.

**A fence says when texels can be written again.** Core Animation does not tell when the compositor
stops reading what a commit took out of sight. A hidden layer goes between two surfaces of one
texel in that commit, and `IOSurfaceIsInUse` turns false for the first when the compositor has
moved on: 8 ms later at 120 Hz, two frames at most. The fence is raised when a sixteenth of the
pages waits for it. If nobody is looking at the window, eight syncs do.

**The adaptive policy counts eight glyphs as a node.** A screen with 4,096 glyphs used to go to
Metal and its 100 MB.

## Alternatives Considered

- **One sheet, replaced when full.** With a run or a word in place of a glyph, new text is new
  pictures, and the sheet filled up at every screenful. Replacing it points every layer at another
  surface in one frame: at 120 points a frame `feed` had a 99th percentile of 5.4 ms, against 1.3
  ms with pages.
- **A layer per word.** Words repeat and lines do not, but there are twice as many: at 120 points a
  frame, 592 against 551 µs of main-thread work, with overlapping ranges.
- **Waiting a fixed time before writing texels again.** No surfaces for a fence, but any number is a
  guess about another process under load.
- **One large surface, with memory only for the rows in use.** Not how it is charged, as measured
  above.
- **Writing without locking the surface.** It would save the 13 µs on systems where memory is
  shared with the GPU, against what `IOSurface` documents.
- **`CATextLayer`, or a layer drawn by Core Graphics per label.** A backing store per label, and
  text that measures and looks different from the one on Metal.

## Consequences

MacBook M4, macOS 26.6.2, `--release`, interleaved runs, medians. The iOS simulator and the
Android emulator were open.

| Measure | Layer per glyph | Layer per run |
| --- | ---: | ---: |
| `mail`, opening messages: longest frame's main-thread work | 11.1 ms | 4.8 ms |
| `mail`, opening messages: sync with Core Animation, mean | 1.74 ms | 0.75 ms |
| `feed`, 12 points a frame: main-thread work p50 | 94 (90 to 112) µs | 105 (63 to 121) µs |
| `feed`, 12 points a frame: main-thread work p99 | 808 (787 to 857) µs | 641 (473 to 808) µs |
| `feed`, 12 points a frame: late frames in 240 | 3 (2 to 4) | 1 (1 to 1) |
| `feed`, 60 points a frame: main-thread work p99 | 1,097 (1,064 to 1,225) µs | 1,179 (1,103 to 1,312) µs |
| `feed`, 60 points a frame: peak memory | 23 (22 to 23) MB | 24 (23 to 25) MB |
| `list`: process CPU per frame | 327 (289 to 405) µs | 378 (220 to 429) µs |
| `tiles`: main-thread work p99 | 503 (494 to 547) µs | 621 (520 to 713) µs |

Peak memory did not change in the others: 23 MB in `feed`, 19 to 20 in `list` and `tiles`.

Part of the gain in `mail` comes from telling Core Animation a track in a few curves (ADR-0034,
version 1.1).

Text in a scrolling list costs about the same as before: the layers saved pay for putting pictures
together. A label that changes on every frame costs a new picture each time, where a digit used to
be another crop.

`IOSurfaceIsInUse` is documented for surfaces, not for commits. A test cannot see the compositor of
the display, so the fence was checked by looking: recordings of flings on the iOS 27.0 simulator
showed no text out of place.

A conformance case changes a scene at random and compares its pixels with those of the same scene
drawn anew. It found text painted out of order, when a layer that was free took a run under one it
overlaps, and the edges of scaled text filtered in two ways, by whether its picture touched the edge
of a page. Pages now have a clear margin of one texel.

## References

- [ADR-0009](adr-0009-presenting-through-compositor-layers.md),
  [ADR-0031](adr-0031-a-glyph-atlas-that-collects.md),
  [ADR-0034](adr-0034-animations-baked-into-the-scene.md)
- `crates/aratu-metal/src/runs.rs`, `crates/aratu-metal/src/pages.rs`,
  `crates/aratu-metal/src/fence.rs`, `crates/aratu-scene/src/shelves.rs`
