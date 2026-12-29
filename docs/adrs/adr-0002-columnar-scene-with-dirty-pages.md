# ADR-0002: Columnar Scene, with Stable Slots and Dirty Pages

**Status:** Accepted
**Date:** 2026-12-19, amended 2026-12-24
**Version:** 1.1

---

## Context

**Problem:**
Aratu's thesis is to do less work per frame than native. For that, the cost of a frame has to follow
the size of the **change**, not the size of the scene. A scene of 100,000 quads in which one moves
cannot cost 100,000 quads.

**Requirements:**

- Moving one quad uploads a small, fixed fraction of data to the GPU
- Scrolling or dragging a whole group touches no quad
- The scene does not depend on the GPU, so that it can become a snapshot on disk and cross threads

---

## Decision

- **Columns.** Each layer keeps one `Vec` per field: `rects` (position and size, changes a lot) and
  `styles` (color, radius, border; changes little). Each column has its own buffer on the GPU.
- **Stable slots.** A quad stays in the same slot for its whole life. `QuadId` is slot plus
  generation; removing increments the generation, and the slot freed last is reused first.
- **Dirty pages.** One bit for every 64 slots of each column. The renderer uploads only the marked
  pages, joining neighboring ones into a single write.
- **Per-layer offset.** The layer's translation goes into a 32-byte uniform, and the vertex shader
  adds it. Scroll and pan touch no rect at all.
- **A free slot is an empty rect**, which the vertex shader collapses.
- **A layer fits in a line of the cache** (version 1.1). It is walked several times in a frame, to
  place it, to look for changes and to show it, and most layers have boxes only. So the columns of
  its boxes, pictures and glyphs are made when something is put in them. A layer takes 120 bytes and
  took 664, and placing 180 of them that turn takes 32,000 cycles of a slow core, not 82,000
  (MacBook M4, `examples/tiles --spin`, `--release`).

Measured in the tests of `crates/aratu-render/tests/quads.rs` and in the `rects` example
(MacBook M4, 2026-12-19):

| Change                                   | Bytes uploaded | Writes |
| ---------------------------------------- | -------------: | -----: |
| Move 1 quad among 10,000                 |          1,024 |      1 |
| Move the whole layer                     |             32 |      1 |
| Remove 1 quad                            |    up to 1,024 |      1 |
| `rects --auto`, 100,000 quads, per frame |             48 |      2 |
| First frame, 100,000 quads               |      3,200,096 |      6 |

---

## Alternatives Considered

- **A `Vec` of structs re-uploaded whole every frame.** It is the simplest, and it costs 3.2 MB per
  frame with 100,000 quads, whether one changes or all of them do.
- **A single dirty range (lowest and highest changed slot).** Two distant changes would re-upload
  almost the whole column. The page bitset limits the waste to 1 KiB per touched page and takes 25
  words for 100,000 slots.
- **Rebuilding the scene every frame**, as Zed's GPUI does. Simple and stateless, but the cost goes
  back to being proportional to the scene.
- **Rect and style in the same buffer.** Every move would re-upload color, radius and border that
  did not change.

---

## Consequences

**Positive:**

- Frame cost proportional to the change, locked in by tests that count bytes
- Columns are `Pod`: snapshot and copy between threads are `memcpy`

**Negative:**

- **Paint order tied to slot order.** There is no inserting in the middle of the layer. To raise a
  quad (dragging), the example moves it to a layer above. Fine-grained z-order between siblings will
  need another technique in the node tree. No mitigation for now.
- **A free slot is still an instance.** A layer that shrinks a lot draws holes until they are
  reused. Compaction waits until we measure that it hurts.
- **Hit testing is a linear scan** of the columns. It is enough for the spike; the node tree brings
  a spatial index.

---

## Prior Art

- [Data-Oriented Design](https://www.dataorienteddesign.com/dodbook/), by Richard Fabian: data laid
  out by how it is read, each field of all things side by side, and not all fields of one thing.
- [Closing keynote of RustConf 2018](https://kyren.github.io/2018/09/14/rustconf-talk.html): an
  index with a generation, so that an old handle never reaches what has its slot now.

---

## References

- `crates/aratu-scene/src/layer.rs`, `crates/aratu-scene/src/dirty.rs`
- `crates/aratu-render/tests/quads.rs`
- ADR-0003
