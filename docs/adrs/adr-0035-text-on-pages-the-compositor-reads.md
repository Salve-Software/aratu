# ADR-0035: Text on pages the compositor reads

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.4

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

**A page is as wide as its lines** (version 1.2): as the widest of the runs about to go on it, or as
many such columns as 1,280 texels hold. Every page was 1,280 texels wide, and beside a line of 780
nothing else fits, so a third of the memory of a long text was never written. A text area on macOS
peaks at 24.3 MB in place of 27.5, and a long text that is read at 25.2 in place of 26.7. A list of
short texts takes what it took.

**A page is made once its runs have their places** (version 1.3). Its size was a guess from the runs
about to come, and a text shown forty times counted as forty. Now the runs that no open page has
room for get their places on a page with no surface yet, the tallest first, which takes a fifth
fewer rows. At the end of the sync the surface is made with the rows they took, half more for the
first page and a quarter more for the others, and at least 512 by 62 texels, so that a label that
changes finds room.

| Texels open, in thousands | Before | After | Shown |
| --- | ---: | ---: | ---: |
| `list`, 1,000 rows, scrolled | 320 | 160 to 200 | 61 to 83 |
| `feed`, 1,000 posts, scrolled | 570 | 550 | 299 to 342 |
| `feed`, 1,000 posts, flung | 652 | 550 to 625 | 302 to 339 |
| `tiles`, a title and a label that changes | 79 | 35 | 6 |

The peak memory of `list` goes from 18.8 to 18.5 MB, and that of the others stays within what runs
differ by.

**A free layer waits for text on its own page**, since going to another surface is what costs. New
text goes first to the page with the most free layers.

**A fence says when texels can be written again.** Core Animation does not tell when the compositor
stops reading what a commit took out of sight. A hidden layer goes between two surfaces of one
texel in that commit, and `IOSurfaceIsInUse` turns false for the first when the compositor has
moved on: 8 ms later at 120 Hz, two frames at most. The fence is raised when a sixteenth of the
pages waits for it. If nobody is looking at the window, eight syncs do.

**In the simulator a page is an image** (version 1.1, `pages/sheets.rs`). Core Animation asks about
the attributes of a surface for each layer that shows it, when the layer is committed. On a system
that answers from memory it shares. In the simulator each question goes to another process:

| 100 new layers that show text, ms to commit | A surface they share | A new image they share | A new image each |
| --- | ---: | ---: | ---: |
| iOS 27.0 simulator | 13.5 to 14.8 | 1.3 | 2.1 |
| macOS 26.6.2 | 0.5 | 2.9 | 3.3 |

So there the runs that are new in a sync go together to an image as large as they need, which goes
with the last of them. Nothing is written twice, so nothing waits for a fence. The feature `stills`
does the same on macOS, where the conformance cases compare its pixels.

Pictures of less than 256 KB are images there too. A larger one is a surface as everywhere else
(version 1.4), for Core Animation copies an image on the main thread, in the commit that shows it:

| A new picture, ms to commit on macOS 26.6.2 | An image | A surface |
| --- | ---: | ---: |
| 100 by 100 pixels | 0.13 | 0.05 |
| 256 by 256 | 0.40 | 0.06 |
| 1,024 by 1,024 | 5.5 | 0.08 |
| 2,048 by 2,738 | 30 | 0.18 |

**The adaptive policy counts eight glyphs as a node.** A screen with 4,096 glyphs used to go to
Metal and its 100 MB.

## Alternatives Considered

- **Images everywhere.** One way for all, and no fence. On the systems that people use, a screen of
  new text would take five times as long to commit, and its texels would be in memory twice.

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

In the simulator, the work of the frame that mounts a screen of xplat-benchmarks, in ms, with
surfaces and with images. The least that a mount can take there is a frame of 16.7 ms:

| | Work, surfaces | Work, images | Mount, surfaces | Mount, images |
| --- | ---: | ---: | ---: | ---: |
| A dashboard, S | 18.5 | 1.7 | 18.5 | 16.7 |
| Tiles that wrap, S | 22.7 | 2.8 | 22.8 | 16.7 |
| Tiles that wrap, L | 25.8 | 4.6 | 25.8 | 16.7 |
| Cards with shadows and gradients, L | 36.8 | 19.4 | 46.1 | 19.6 |
| A plain page that scrolls, L | 45.4 | 26.1 | 49.4 | 26.2 |

None of this tells how long a phone takes.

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
  `crates/aratu-metal/src/fence.rs`, `crates/aratu-metal/src/stills.rs`,
  `crates/aratu-scene/src/shelves.rs`
