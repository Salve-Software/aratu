# ADR-0077: A scene drawn by the processor

**Status:** Accepted
**Date:** 2026-12-23
**Version:** 2.1

---

## Context

Everything Aratu shows is drawn by a GPU, or by the system's compositor on Apple systems. Three
things have no answer that way:

- **A test cannot see a screen.** `Headless` reads what an app says, and a machine that runs tests
  often has no GPU.
- **A phone whose Vulkan driver fails shows nothing.**
- **A calm Android screen loads a driver.** `examples/mail` takes 17.2 MB of PSS on the emulator and
  the same app in Views 15.8. 2.1 MB of it are the Vulkan driver, which no other process there uses.

## Decision

`aratu-raster` keeps a scene as the last message left it (ADR-0057), and draws it with the
processor. What it draws into is a trait, `Surface`: rows of RGBA pixels with a stride, so the
memory may be its own or the system's. A message tells it what to change, and it tells back which
layers look different and where, because it has the old slots to compare.

It draws what the shaders draw: the same distance from the edge of a box, the same integral for a
shadow, the same samples of a texture. The conformance tests of the backends hold it to that.

What makes it quick is that a row of a box has one color but at its ends:

- A box of whole pixels is filled by rows. Colors blend two channels at a time in one word, which
  the compiler turns into vectors.
- A round box or one with a border computes the ends of a row, and rows that are alike once.
- A gradient goes over a row in fixed-point steps.
- A shadow is a mask of its corner, kept for the last 16 kinds of corner.
- Glyphs at whole pixels copy their coverage. Turned layers compute each pixel that is not well
  inside of a box.
- What the box above hides is skipped, by the same plan as on a GPU (ADR-0056).

It has one thread, and no code by hand for one kind of processor.

## Alternatives Considered

- **The processor as one more `Gpu` of the shared renderer** (ADR-0060). It was the first version.
  It drew the same pixels in the same time, but its textures were copies of the images, and writes
  to memory without a name could not tell what they altered.
- **tiny-skia or vello_cpu.** They draw paths. A round box would be one, with edges by other rules
  than the shaders', and tiny-skia has no blur. There would be a second translation of the scene,
  and the conformance tests would need slack to hide the difference.
- **A software Vulkan driver, SwiftShader or lavapipe.** The same code as on a GPU, and a compiler
  of shaders in every app.
- **`Canvas` of Android.** A call through JNI for each box, and only on Android.
- **Drawing each kind of element by hand in the shell**, only for what a calm screen has. Quicker to
  write, and a third set of rules for what a box looks like.

## Consequences

A whole screen of 1080 by 2424 at a scale of 2.625, on one core of an M4, medians in ms:

| Screen of xplat-benchmarks, size M | Time |
| --- | ---: |
| nested-chain | 0.29 |
| text-flow | 0.50 |
| grid-dashboard | 0.69 |
| flex-wrap-tiles | 0.84 |
| tree-fanout | 1.07 |
| A plain page | 1.60 |
| styled-cards | 1.61 |

- Against Metal at most 1.24% of the channels of a screen are off by one level, and none by two to
  five. 9 to 11 of 10.5 million are off by more, at the edges of the cards that are turned.
- A million random boxes were drawn by the quick way and pixel by pixel, and differ by 3 levels of
  255 at most. The test keeps 3,000 of them.
- **What a box can look like is written twice**, in WGSL and in Rust. A conformance case for each
  new look is what keeps them alike.
- A cheap phone was not measured. Its cores are several times slower than the M4's, so a whole
  screen per frame is not for scrolling there.
- An app has it in its library only if it uses it. On Android every app does (ADR-0078).
- Images and letters are read from the scene's memory, which it shares (ADR-0031).

## References

- [ADR-0008](adr-0008-one-backend-contract-with-conformance-tests.md),
  [ADR-0056](adr-0056-boxes-drawn-by-what-shows-of-them.md),
  [ADR-0060](adr-0060-one-renderer-for-every-gpu.md),
  [ADR-0078](adr-0078-android-screens-as-surfaces.md)
- `crates/aratu-raster`, `docs/benchmarks/2026-12-21-android-inbox.md`
