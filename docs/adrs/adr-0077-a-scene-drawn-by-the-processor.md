# ADR-0077: A scene drawn by the processor

**Status:** Accepted
**Date:** 2026-12-23, amended 2026-12-29
**Version:** 2.5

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
- Of a row that a corner cuts, only the edge is computed (version 2.4). Where it begins and where it
  is whole come from the arc, for boxes, pictures and clips.
- A gradient goes over a row in fixed-point steps.
- A shadow is a mask of its corner, kept for the last 16 kinds of corner.
- Glyphs at whole pixels copy their coverage. Turned layers compute each pixel that is not well
  inside of a box.
- A picture that nothing turns goes a row at a time (version 2.3). One as large as it is shown is
  blended as it is. Of any other, a row of texels is stretched once and kept for the next row of
  pixels, which mixes the same two or the next ones, with 256 steps between two texels. Only the
  ends of a row are looked at for round corners.
- What the box above hides is skipped, by the same plan as on a GPU (ADR-0056).
- A look at a layer goes by pages of 64 boxes, pictures or letters, whose bounds are known (version
  2.5). A page out of sight is passed over, and so is one inside of what is painted already, as it
  tells nothing new.

**What is large is drawn by several threads** (version 2.2). The parts of a frame are cut in bands
of 128 rows, which up to four threads take one by one. There is one more for each 300,000 pixels, so
a small change starts none. They live for that frame only, and each has its own masks of shadows and
corners. Letters and images are only read, and shared.

It has no code by hand for one kind of processor.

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
- **Letters blended eight pixels at a time**, channel by channel, for the compiler to make vectors
  of. The rows of letters are too short: 16.0 to 20.6 instructions a pixel in place of 13.9.
- **Drawing each kind of element by hand in the shell**, only for what a calm screen has. Quicker to
  write, and a third set of rules for what a box looks like.

## Consequences

A whole screen of 1080 by 2424 at a scale of 2.625, medians in ms, with one thread and with four, on
the fast cores of an M4 and on its slow ones (`taskpolicy -b`), which are nearer to a cheap phone's:

| Screen of xplat-benchmarks, size M | One | Four | One, slow | Four, slow |
| --- | ---: | ---: | ---: | ---: |
| nested-chain | 0.26 | 0.17 | 1.9 | 1.1 |
| text-flow | 0.51 | 0.15 | 3.9 | 0.6 |
| grid-dashboard | 0.70 | 0.28 | 7.2 | 2.0 |
| flex-wrap-tiles | 0.83 | 0.28 | 6.7 | 1.9 |
| tree-fanout | 1.04 | 0.44 | 7.2 | 2.2 |
| A plain page | 1.86 | 0.41 | 11.7 | 2.8 |
| styled-cards | 1.89 | 0.40 | 13.9 | 2.8 |

- Against Metal at most 1.24% of the channels of a screen are off by one level, and none by two to
  five. 9 to 11 of 10.5 million are off by more, at the edges of the cards that are turned.
- A million random boxes were drawn by the quick way and pixel by pixel, and differ by 3 levels of
  255 at most. The test keeps 3,000 of them. So were 200,000 pictures, which differ by 2 at most.
  With version 2.4, 300,000 other boxes and 200,000 other pictures differ by 3 at most.
- **Pictures** were sampled pixel by pixel before version 2.3, in ns a pixel on a fast core of an
  M4:

  | | Pixel by pixel | By rows |
  | --- | ---: | ---: |
  | As large as it is shown | 7.2 to 7.6 | 0.6 |
  | A little smaller | 7.6 | 2.0 |
  | The same, with round corners | 10.1 | 2.2 |
  | At half its size | 7.0 | 2.9 |
- **Each pixel of the square around a corner** was computed before version 2.4, 14,400 of them for
  an avatar of 120 pixels. In millions of instructions for a whole screen of 1170 by 2532:

  | Screen of the examples | Each pixel | The edge |
  | --- | ---: | ---: |
  | `mail`, the inbox | 35.8 | 16.6 |
  | `chat` | 33.8 | 16.1 |
  | `cards` | 50.0 | 16.3 |
  | `feed` | 32.7 | 21.0 |
  | `shopping` | 9.8 | 9.2 |
- **Each box and each letter of a layer** was looked at in every frame before version 2.5, for what
  a tile shows and for where the layer ends. In thousands of instructions for a frame of the
  surfaces (ADR-0078):

  | What changes | Each one | By pages |
  | --- | ---: | ---: |
  | A text beside 1,000 boxes | 185 | 70 |
  | A text beside 10,000 | 506 | 78 |
  | A color beside 1,000 | 228 | 102 |
  | A color beside 10,000 | 548 | 110 |
  | A letter in a field over 100 cards | 294 | 120 |
- **What a box can look like is written twice**, in WGSL and in Rust. A conformance case for each
  new look is what keeps them alike.
- A cheap phone was not measured. A whole screen takes the slow cores up to a third of a frame at
  120 Hz with four threads, which is for a screen that opens and not for one that scrolls.
- To start a thread takes 0.02 to 0.1 ms, which is what 300,000 pixels have to be worth.
- An app has it in its library only if it uses it. On Android every app does (ADR-0078).
- Images and letters are read from the scene's memory, which it shares (ADR-0031).

## References

- [ADR-0008](adr-0008-one-backend-contract-with-conformance-tests.md),
  [ADR-0056](adr-0056-boxes-drawn-by-what-shows-of-them.md),
  [ADR-0060](adr-0060-one-renderer-for-every-gpu.md),
  [ADR-0078](adr-0078-android-screens-as-surfaces.md)
- `crates/aratu-raster`, `docs/benchmarks/2026-12-21-android-inbox.md`
