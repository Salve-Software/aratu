# ADR-0057: The drawing thread is told by messages

**Status:** Accepted
**Date:** 2026-12-22
**Version:** 1.2

---

## Context

On Android the app's thread wrote what changed straight into the GPU's buffers, under a lock that
the thread that draws held while it recorded a frame (ADR-0037). To do so it also called the driver:
to ask how far the GPU was, to make buffers, textures and descriptor sets, and to destroy them.

In the suite's scenarios on the emulator, 2 to 9 ms of the app's thread went there on frames whose
layout took 0.2 ms. The emulator's Vulkan driver keeps a pipe of 4.7 MB to the host for each thread
that calls it (ADR-0039), so the app had two: 8.2 of the 19.1 MB that a small one took. Views took
between 15.4 and 16.3.

A store that a frame on the GPU was still reading was also written whole somewhere else, however
little had changed.

## Decision

**The app's thread copies what is new into a message, and calls no driver.** `Told::tell`, in
`aratu-render`, takes the pages that changed of either column, the places of layers, their tracks,
the images that show for the first time and the texels of the letters, both by reference since
version 1.2 (ADR-0031). It leaves the scene clean and knows what the other side has: how much room
each store was given, which images and which atlas.

**The drawing thread owns everything on the GPU.** As a frame begins, once there is an image to draw
in, it swaps the message for an empty one, which is all that the lock covers, and applies it. The
shader each box goes to (ADR-0056) is chosen there too, from the pages of the message.

**What nobody took is told again with the rest.** When the GPU is behind, the app tells a second
time before the first message is taken. What is in it is marked as changed again, and one message is
made of both, with each page once and as it is now. The frame shows the last state told.

**A store that a frame reads is changed where it is, by the GPU.** The pages go to a staging buffer,
and the next frame copies them before its pass, past a barrier that waits for the vertices of the
frame before. A store no frame reads is written in place, as before, and one that outgrew its room
is told whole and goes to another.

**The backend says when it has nothing.** After its memory was given back, or the device was lost
and made again, a flag has the app start over with an empty `Told`.

## Alternatives Considered

- **The scene handed to the drawing thread**, as Android's own `RenderThread` takes the views, with
  the app held meanwhile. No copy, but the app would wait whenever the thread waits for the GPU or
  for an image, which ADR-0037 is there to avoid.
- **The app writes into memory the thread made for it beforehand.** One copy instead of two. Blocks,
  textures and staging would have to be asked for and waited for, and each case with none at hand
  needs a copy on the CPU anyway.
- **A second scene on the drawing thread**, kept the same by messages and drawn by the code there
  was. 32 bytes more for each slot and a second atlas of glyphs, 256 KB at least, in an app whose
  own memory is some 1.3 MB.
- **A queue of messages, all applied in order.** Two of them may write the same page, and the copies
  of one frame have no order between them without a barrier for each message.

## Consequences

Android 17 emulator (MacBook M4 host, `ship`), the suite's app at rest, median and range of 4 starts
of each build by turns, `dumpsys meminfo`:

| PSS, KB | Before | Told by messages |
| --- | ---: | ---: |
| Whole app | 19,050 (18,944 to 19,061) | 15,050 (14,955 to 15,115) |
| Native heap | 11,067 (11,019 to 11,079) | 7,049 (7,035 to 7,062) |

The app's thread on a frame of the suite, from the change to the frame handed over, ms, medians of
two runs of 6:

| Scenario, size L | Before | Told by messages |
| --- | ---: | ---: |
| `relayout-resize`, shrink | 1.96, 9.12 | 0.29, 0.25 |
| `relayout-resize`, grow | 4.79, 0.46 | 0.17, 0.15 |
| `relayout-resize`, mount | 5.08, 3.42 | 2.00, 1.84 |
| `insert-remove`, insert | 5.95, 7.92 | 1.31, 1.12 |
| `insert-remove`, mount | 7.33, 6.57 | 4.93, 5.79 |
| `tree-fanout`, mount | 2.02, 5.02 | 1.83, 1.60 |

Each change is copied twice, the second time by the other thread. Changing one box costs a kilobyte
more in the first copy, for the shader of a box is chosen from both of its columns. A message keeps
at most 64 KB of each kind for the next one.

The first time the keyboard moves with a frame, the app's thread shows that frame itself (ADR-0044),
and on the emulator it gets its pipe then. A phone's driver has no such pipe, and how much memory
this saves there is not known; no phone was at hand.

Two tests stand for the hard parts: one makes 7,200 rounds of random changes, leaves a third of the
messages untaken and compares what adds up to the scene; the other keeps the GPU late with copies,
changes the scene under the frame and checks both frames. The second fails on KosmicKrisp, lavapipe
and SwiftShader when the pages are written in place.

Since version 1.1 Metal and wgpu are told by the same messages (ADR-0060), taken by the thread of the
app.

## Prior Art

- [How cc works](https://chromium.googlesource.com/chromium/src/+/HEAD/docs/how_cc_works.md): the
  commit, in which Chromium hands what is new from the thread of the page to the one that draws it.

## References

- [ADR-0037](adr-0037-drawing-on-a-thread-apart-on-android.md),
  [ADR-0039](adr-0039-vulkan-by-hand-on-android.md),
  [ADR-0044](adr-0044-the-screen-and-the-keyboard-together.md),
  [ADR-0056](adr-0056-boxes-drawn-by-what-shows-of-them.md),
  [ADR-0060](adr-0060-one-renderer-for-every-gpu.md)
- `crates/aratu-render/src/changes.rs`, `crates/aratu-render/src/renderer.rs`,
  `crates/aratu-shell/src/android/painter.rs`
