# ADR-0031: A glyph atlas that grows, and collects what no layer draws

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.0

---

## Context

The atlas was 1024 by 1024 texels for good (ADR-0007), and a glyph it had no room for was recorded
as one that draws nothing. Each glyph takes up to four rasters, one per quarter of a pixel. Seven
styles of Latin text (34 to 11 points, three of them regular) filled it: at 2x, 2,598 of 3,542
letters were drawn; at 3x, which every current iPhone has, 653.

The compositor path had the same problem in another place. Each color of text had a tinted copy of
the rows of the atlas in use, kept for the life of the process. Twenty labels whose color changed
every frame reached 231 MB in 240 frames.

## Decision

**The atlas is a heap whose roots are the scene's glyph columns.** Nothing is counted while glyphs
come and go. When a region does not fit:

- Below two million texels the atlas doubles its height. No region moves, so no instance is
  written; the backends upload the rows in use to a larger texture.
- Past that, the styles of every layer's glyphs say which regions are in use. If they take less
  than a quarter of the atlas, they are packed into a new one, tallest first, and the rest is
  dropped. If they take more, it doubles again, up to 4096 by 4096.

**The text system runs it.** `TextSystem::emit` receives the scene. When a glyph finds no room it
calls `Scene::make_room` with the regions the label placed so far, follows the regions that moved in
its cache, and starts the label over. A label either gets all of its glyphs or fills 16 million
texels.

**A packed atlas is a new texture.** `Atlas::generation` changes when regions move. The GPU
backends then make another texture instead of writing over the one a frame in flight may be
reading.

**Shelves take the region that wastes the least**: the lowest shelf tall enough and at most half as
tall again as the glyph, or a new one.

**One sheet of tinted glyphs on the compositor path.** It holds each glyph once in each color it is
shown in. A new text or a new color moves a node's `contentsRect` and leaves its `contents`. When the
sheet fills up, another one takes the glyphs shown now, with between two and eight times their
area.

**Color glyphs leave too.** Past 4 MB of them, the ones no layer shows are removed, and the next
round comes at twice what was left.

**Dense displays take two offsets of a glyph.** From 2.5 pixels per point, glyphs sit on half
pixels: the error is at most a quarter of a pixel, under a tenth of a point.

## Alternatives Considered

- **Counting the uses of each glyph.** Eviction would be exact, at the cost of a counter write per
  glyph on every text change and every recycled row, to serve an event that is rare.
- **Evicting by recency.** It needs a time per glyph, and still a scan of what is on screen, since
  evicting a glyph in use blanks it. The room between a quarter and all of the atlas already keeps
  glyphs that come back.
- **Several atlas textures.** No glyph would move, but a layer's text would take a draw call or a
  bound texture per page.
- **Pages of tinted glyphs, shared by color.** Tried first: `tiles` went from 238 to 386 µs of
  main-thread work per frame. Pointing a node at another surface costs Core Animation about 10 µs
  more than moving its `contentsRect` when a dozen nodes change.
- **Dropping glyphs whenever less than half is in use, from the first 256 rows.** Tried first: the
  99th percentile of `feed` went from 0.9 to 4.4 ms, rasterizing again what scrolled back.
- **A signed distance field per glyph**, with one raster for all sizes: rejected in ADR-0007 for its
  sharpness at small sizes.

## Consequences

Measured on a MacBook M4, macOS 26.6.2, `--release`, 240 frames, `bench/ab.py` with interleaved
runs, medians:

| Measure | Before | After |
| --- | ---: | ---: |
| 20 fading labels: peak memory after 240 frames | 231 MB | 27 MB |
| 20 fading labels: main-thread work per frame, p50 | 2,006 µs | 518 µs |
| 20 fading labels: CPU per frame | 1,884 µs | 879 µs |
| `feed`: main-thread work per frame, p99 | 1,052 µs | 845 µs |
| `feed`: time to first frame | 112 ms | 103 ms |
| `tiles`: main-thread work per frame, p50 | 245 µs | 227 µs |

The `tiles` and `feed` ranges overlap; peak memory did not change in either.

| Measure | Value |
| --- | ---: |
| Rows for the same Latin text, best fit against arrival order | 26% fewer |
| Rows for 3,000 CJK glyphs | 0 to 1% fewer |
| Doubling a small atlas | 58 to 96 µs |
| Packing 300 rasters used by 1,000, 10,000 and 100,000 glyphs | 0.10, 0.39 and 3.1 ms |
| 60 lines in four styles at 3x, rasters with four and with two offsets | 877 and 513 |

Packing and changing sheets happen inside a frame. On the compositor path a new sheet points every
glyph node at it, about 3 µs each for a thousand nodes: a frame of 3 ms, a few times as the first
screens fill the sheet. Spreading it over frames is possible, since the old sheet stays valid while
some node shows it.

A glyph larger than 4096 pixels on a side is still not drawn. The CPU keeps a copy of the atlas
beside the texture, as before.

## References

- [ADR-0007](adr-0007-text-through-a-glyph-atlas.md), [ADR-0009](adr-0009-presenting-through-compositor-layers.md),
  [ADR-0029](adr-0029-color-glyphs-as-pictures-and-the-platforms-fallback.md)
- `crates/aratu-scene/src/atlas.rs`, `crates/aratu-text/src/lib.rs`, `crates/aratu-metal/src/tints.rs`
- `time_making_room_in_the_atlas` and `time_a_screen_of_latin_text` print the timings and counts
