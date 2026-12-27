# ADR-0060: One renderer for every GPU

**Status:** Accepted
**Date:** 2026-12-22
**Version:** 1.1

---

## Context

Three backends drew the same scene, each with a renderer of its own of 700 to 800 lines: Metal,
Vulkan and wgpu. They kept layers, columns, textures and draws by other rules, and what one gained
stayed in it. Boxes drawn by what shows of them (ADR-0056) were in two, the scene told by messages
(ADR-0057) in one. Metal, which draws busy screens on iOS and macOS, had neither, and shaders of its
own: a frame of 128 boxes one in another took an M4 1.10 ms on its GPU, where the Vulkan path, going
through two more layers of software, took 0.31.

While the GPU still read the scene's buffers, Metal wrote the whole scene in a second set of them
(ADR-0005, version 1.2), whatever had changed.

## Decision

**`aratu-render` has the renderer, and a backend is an API for it.** `Renderer` takes the messages,
keeps the layers, finds room for their slots in blocks that all share, chooses shaders, skips what
does not show and tells a pass only of the state that changes. Of a GPU it asks, in the traits `Gpu`
and `Pass`: memory for slots, textures, to write either now or before the next frame, how far the GPU
is, and a pass that takes six kinds of calls. That is some 400 lines for Metal or wgpu, and 1,200 for
Vulkan.

**The shaders are one module in WGSL,** translated to SPIR-V for Vulkan and to Metal's language, which
the build compiles to a library. On the way there the numbers that are the same all over a slot are
interpolated as any other, for `flat` ones cost Apple's GPUs more. wgpu takes the source.

**The translations are files of the two crates** (version 1.1), `shaders.metal` and `shaders.spv`, so
that apps do not build the translator. `naga` and what only it needs were 127 of the 1,466 billion
instructions of their first build, and 36 s of the processor (ADR-0125). A test of each crate
translates the module again and fails if the file is old, and writes it with
`ARATU_WRITE_SHADERS=1`.

**What a layer is placed by goes as constants of its draws** on all three, where Metal and wgpu had a
buffer of them.

**Slots a frame still reads are changed by the GPU itself.** The renderer knows the last frame that
read each store. If the GPU is done with it, the slots are written in place. If not, they go to a
buffer that the next frame copies from before its pass. There is one set of buffers. On Metal the CPU
does it, on a spare copy, because of what the first copy of a process costs in memory (ADR-0009).

**Where the app draws on its own thread,** `SceneRenderer` holds both ends of the message.

**A page of small plain boxes is known at a glance.** Which shader each box takes is found on the
app's thread on Metal and wgpu. One pass without branches over the 64 slots tells that they are all
small and have a fill alone, which most are. Only the others are looked at one by one.

## Alternatives Considered

- **The same in Metal's renderer, by hand.** A fourth copy of the rules of ADR-0056, and shaders that
  have to be changed twice.
- **wgpu on all systems.** One renderer too, but with its memory, its calls and its start (ADR-0005,
  ADR-0039).
- **Numbers of 16 bits in Metal's shaders**, as the ones by hand had. With the box's distance and
  colors in halves, seven of eight screens took 10 to 28% longer than with 32 bits, colors as a word
  and the rest interpolated.
- **Writing the scene straight to the GPU where there is one thread,** with no message between. A
  copy less: 0.3 ms with 100,000 boxes that all move, and under 2 µs on a screen of an app. It would
  be a second way for every change to travel.

## Consequences

Time of an M4's GPU for a frame of 1080 by 2424 in the Metal backend, ms, medians of 200 frames, three
times in turns:

| Screen | Before | One renderer |
| --- | ---: | ---: |
| text-flow, size M | 0.100 | 0.053 |
| list-scroll | 0.172 | 0.098 |
| styled-cards | 0.180 | 0.095 |
| grid-dashboard | 0.172 | 0.097 |
| flex-wrap-tiles | 0.142 | 0.064 |
| nested-chain | 0.420 | 0.076 |
| nested-chain, size L | 1.102 | 0.105 |
| tree-fanout | 0.340 | 0.213 |
| tree-fanout, size L | 0.439 | 0.281 |
| 100,000 glyphs | 1.334 | 1.266 |
| 2,000 images | 1.870 | 1.952 |

- Images take 3 to 5% longer, and so do 3,600 small shadows and boxes in turns.
- Vulkan and wgpu draw as before, in the same calls. The Android library of `examples/mail` has 7 KB
  less.
- The app's thread takes about as long as before to hand over a frame of the Metal backend: 34 to 60
  µs with 1,000 boxes that move of 1,000 to 100,000. With 100,000 that all move it takes 0.73 instead
  of 0.15 ms, for the two copies and the look at every page.
- Whoever changes a shader has two files to write anew. The tests say so, and how. If two people
  change shaders at once, the files are in each other's way, and are written anew too.
- With ten free cores the first build of an app takes no less by the clock, as the translator is not on
  its longest path. With three it is 7 s of 83, by the graph.
- A case that only one GPU does well has to fit the traits, or be left out.

A test runs the renderer on a GPU made up in memory, whose frames are done as late as the test wants:
3,600 frames of random scenes show what they were told, and nothing is written where a frame still
reads. The pixel tests pass on Metal, on macOS and in the iOS simulator, on the IOSurface target, on
wgpu, and on three Vulkan drivers with the validation layer on.

## Prior Art

- [Naga](https://github.com/gfx-rs/wgpu/tree/trunk/naga), which translates the one module of
  shaders.

## References

- [ADR-0005](adr-0005-direct-metal-backend-on-apple-platforms.md),
  [ADR-0008](adr-0008-one-backend-contract-with-conformance-tests.md),
  [ADR-0039](adr-0039-vulkan-by-hand-on-android.md),
  [ADR-0056](adr-0056-boxes-drawn-by-what-shows-of-them.md),
  [ADR-0057](adr-0057-the-drawing-thread-is-told-by-messages.md),
  [ADR-0125](adr-0125-what-a-new-app-compiles.md)
- `crates/aratu-render/src/gpu.rs`, `crates/aratu-render/src/renderer.rs`,
  `crates/aratu-render/tests/renderer.rs`, `crates/aratu-metal/tests/shaders.rs`
