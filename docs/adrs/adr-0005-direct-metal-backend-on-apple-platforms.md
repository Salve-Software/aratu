# ADR-0005: Direct Metal Backend on Apple Platforms

**Status:** Accepted
**Date:** 2026-12-19
**Version:** 1.4

---

## Context

**Current Situation:**
The renderer uses wgpu (ADR-0004). The first benchmark against AppKit
(`docs/benchmarks/2026-12-19-macos-rects.md`) showed that Aratu wins comfortably on a large scene
and loses on a scene of real size.

**Problem:**
With 1,000 quads, on the MacBook M4:

| Measure                 | aratu   | appkit-layers |
| ----------------------- | ------: | ------------: |
| Process CPU, 600 frames | 0.93 s  | 0.34 s        |
| Peak memory             | 178 MB  | 17 MB         |
| Frame interval p99      | 9.20 ms | 8.36 ms       |

The three losses come from the GPU layer and the frame loop, not from the scene:

- 89 MB of fixed GPU memory, in 2 MB blocks, which appear on the first `write_buffer`. In plain
  Metal, only a `storageModePrivate` buffer as a copy destination produces those blocks; with a
  shared buffer the whole process stays at 5 MB.
- 45 MB from three 2400 x 1600 drawables.
- About 0.4 ms per frame on the main thread for two draw calls, plus helper threads.
- A loop driven by `request_redraw`, and not by a display link.

**Requirements:**

- Beat `appkit-layers` with 1,000 quads in process CPU, memory and frame pacing
- Keep the advantage with 10,000 and 100,000
- The pixel tests keep passing, with no change to the scene or to the renderer's API

---

## Decision

Write a Metal backend for iOS and macOS, behind the same renderer interface:

- instance and uniform buffers in `storageModeShared`, written straight into the mapped memory, with
  no intermediate buffer and no blit
- two drawables (`maximumDrawableCount = 2`)
- frame loop driven by `CADisplayLink`
- shader in MSL, compiled at build time when possible

wgpu remains the backend for Android (Vulkan) and for the tests until there is a number that
justifies replacing it there too.

### Result

Implemented in `crates/aratu-metal`, with the same eight pixel tests as the wgpu backend. Measured
with 1,000 quads in `pan` (`docs/benchmarks/2026-12-19-macos-rects-metal.md`):

| Measure                 | wgpu    | Metal   | appkit-layers |
| ----------------------- | ------: | ------: | ------------: |
| Main-thread work p50    | 392 µs  | 127 µs  | 285 µs        |
| Process CPU, 600 frames | 0.84 s  | 0.52 s  | 0.33 s        |
| Peak memory             | 175 MB  | 109 MB  | 17 MB         |
| Frame interval p99      | 9.01 ms | 9.00 ms | 8.36 ms       |

Two requirements were met in full: the advantage with 10,000 and 100,000 quads held, and the pixel
tests pass on both backends. The first one was met in part. The main thread now does less work than
AppKit's at every size, and process CPU wins when the quads move. CPU with the scene only panning,
and memory, are still behind.

There is no way for memory to pass on macOS: a minimal Swift app with a `CAMetalLayer` window takes
101 MB on this Mac, 49 of them in a fixed driver pool that appears with the window, and not only
with a private buffer as the Context assumed. The display link loop was left for later.

### Shaders compiled at build time (version 1.1)

The backend compiled `quad.metal` from source every time a process created its pipelines. A build
script now compiles it into a Metal library for the target's SDK (`xcrun metal`, `xcrun
metallib`), embedded in the binary and loaded with `newLibraryWithData`. A build with no Metal
toolchain keeps compiling the source at run time, and so does a system that does not take the
library.

MacBook M4, `rects --backend metal`, one fresh process per run, 12 interleaved runs:

|                        | from source | built library |
| ---------------------- | ----------: | ------------: |
| library, median        | 459 µs      | 26 µs         |
| library and pipelines  | 1,490 µs    | 1,080 µs      |

The first time a process sees a given source the difference is larger: 145, 159 and 323 ms to
compile it in three such runs, against 0.05 ms to load the library. What the library does not
remove is the pipelines' own first compilation, 157 ms in the one run that had it.

On the iOS simulator the first launch after an install took 1.13 s of first-frame work from
source and 0.96 s with the library, and later launches 117 to 140 ms either way: there the setup
is slow for other reasons, and the simulator is not a device.

### Buffers in flight (version 1.2)

The CPU writes in the same shared buffers the GPU reads, and nothing kept it from writing the next
frame while the last one was still being drawn. That frame then showed the next one's data, whole or
in part. A test that holds the GPU back with an event reproduced it every time; running normally,
the GPU was still busy in 1 of 200 frames of `tiles --spin` with 1,800 tiles, and in none of
`rects`.

The renderer now keeps the last command buffer of each set of buffers. When the scene changed and
the GPU has not finished with the set in use, it moves to a second one, made the first time that
happens, and writes the whole scene there. When both are busy it waits for the older. The common
case reads one status: main-thread work in `rects` with 10,000 quads stayed within the noise of
three comparisons (107 to 120, 126 to 113 and 117 to 113 µs p50).

### wgpu left out of macOS apps (version 1.3)

The backends of our own draw every app on macOS, and wgpu stayed linked only to compare with them.
It is now behind the feature `wgpu` of `aratu-shell`, off by default there: `Backend::Wgpu` answers
`Error::WgpuUnavailable` without it, and `bench/run.py` turns it on. The app of
`bench/rivals/desktop`, built with the `ship` profile, went from 5.83 to 3.11 MB.

### The shared renderer (version 1.4)

The backend draws with the renderer of all of them, with shaders made from the ones in WGSL, and has
one set of buffers: what a frame still reads is changed by the next one (ADR-0060).

---

## Alternatives Considered

- **Staying on wgpu and tuning it.** `MAPPABLE_PRIMARY_BUFFERS` with `MAP_WRITE` on the buffers did
  not remove the 89 MB, and neither did `MemoryHints::MemoryUsage`. wgpu's write path always goes
  through an intermediate buffer and a blit.
- **wgpu-hal.** It removes the validation, but keeps the choice of a private buffer and wgpu's
  command model. Unstable API between versions.
- **Waiting for the GPU before each write.** One set of buffers and no copy, but a scene whose GPU
  time comes near the frame would run the CPU and the GPU one after the other.
- **Three sets written in turn.** What an engine that changes everything does. Here most frames
  change a few pages, and each would be written three times.
- **Accepting the floor.** Flutter and other frameworks that draw on the GPU also pay for their own
  drawables. Rejected: the project's goal is to beat native, and today we lose on the real scene.

---

## Consequences

**Positive:**

- Memory and CPU per frame now depend on what Aratu does, not on what wgpu does
- Control over the instant of presentation and the number of drawables

**Negative:**

- **`unsafe` enters the project.** Calling Metal and Objective-C from Rust requires `unsafe`.
  Mitigation: a small crate of its own, `// SAFETY:` on every block, the rest of the workspace stays
  on `unsafe_code = "forbid"`.
- **Several backends to maintain.** The same pixel tests run on all, and since version 1.4 they share
  the renderer and the shaders.
- **The drawables are still ours.** 2 x 15 MB in this window is the floor of any framework that
  draws its own screen; on an iPhone it is about 24 MB.

---

## Prior Art

- [Triple Buffering](https://developer.apple.com/library/archive/documentation/3DDrawing/Conceptual/MTLBestPracticesGuide/TripleBuffering.html),
  in the best practices of Metal: three sets of what changes, so that neither the CPU nor the GPU
  waits. It is one of the alternatives above.

---

## References

- `docs/benchmarks/2026-12-19-macos-rects.md`
- ADR-0004
