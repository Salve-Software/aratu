# ADR-0039: Vulkan by hand on Android

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.3

---

## Context

Android drew through wgpu since its first screen (ADR-0014). On Apple platforms wgpu had already
gone, for the CPU it costs on every frame (ADR-0005). On Android it was also what the app was mostly
made of: with `naga`, which translated the shaders on the device, it was 26% of the library, and the
inbox of `examples/mail` took twice the memory of the same inbox in Views
(`docs/benchmarks/2026-12-21-android-inbox.md`).

The scene asks little of a GPU: three ways to draw an instance, two columns to read, one blend. And
Android offers one API to ask it with: the oldest version the examples support is 11, and new
devices of 64 bits have had to come with Vulkan 1.1 since version 10.

## Decision

`crates/aratu-vulkan` calls Vulkan through `ash`, which is the bindings and nothing else. It uses
what is in version 1.0, the extensions that show images in a window and, since version 1.1 of this
record, storage buffers in the vertex stage, which are in Vulkan 1.1 or in
`VK_KHR_storage_buffer_storage_class` (ADR-0056).

**All layers share two columns.** A block is a buffer the CPU sees, with the rectangles of a run of
slots and, after them all, their styles. A store of a layer is a range of those slots, and a draw
says at which one it starts, so the buffers are bound once for each block and not once for each
layer. Memory for images, for texels on their way and for descriptor sets is given out in parts of
blocks as well, by the same code (`blocks.rs`), and a part goes back when it is dropped.

**A store is written in place, or whole somewhere else.** The pages that changed go where the GPU
reads them, with no copy in between. When a frame that is not done yet reads the store, all of it is
written to another range and the old one is given back once that frame is done. Metal keeps a second
set of every buffer instead (ADR-0005), and then a change made while the GPU is busy sends the whole
scene again. Since version 1.1 a store that is being read stays where it is, and the next frame
copies the pages that changed over it (ADR-0057).

**A layer's place goes along with its draws**, as 40 bytes of push constants. There is no uniform
buffer, moving a layer uploads nothing, and the thread that draws takes layers along their tracks
(ADR-0037) without writing to memory a frame may be reading.

**Frames are drawn already turned.** Held on its side, a phone tells how its panel stands. The
images are made for the panel, and the constants and the clips are turned, so that the compositor
hands them to the display as they are.

**The shaders are WGSL, translated to SPIR-V** by `naga`, which no app has: the crate has what it
wrote, and a test tells when that is old (version 1.3, ADR-0060). What is the same for a whole quad,
such as its border over its fill, its opacity and its size in pixels, is worked out per vertex. The
simplest shader that draws a box draws it, and none is drawn where another hides it (ADR-0056).

**One thread draws for as long as the process lives.** It gets the GPU ready while there is no
window, takes each window that comes and leaves it when it goes. There was one thread to prepare and
another for each window (ADR-0033, ADR-0037).

wgpu is no longer built for Android. It stays on Linux and Windows, and on macOS to compare with.

## Alternatives Considered

- **wgpu-hal**, the layer under wgpu that checks nothing. As much `unsafe`, an API that changes with
  every version, and buffers, uniforms and rotation still decided there.
- **Instances copied by the GPU** from a small buffer to one it alone sees, which is what wgpu does.
  There would be no second range, and every change would cost a copy and a barrier. The memory of a
  phone is the same for both. Done since version 1.1, but only for a store a frame is still reading.
- **OpenGL for devices without Vulkan**, through wgpu. It would double the APK for devices the
  examples do not run on. The manifest asks for Vulkan, and a store does not offer the app without
  it.
- **GLSL compiled by the NDK**, for its precision qualifiers, as the makers of phone GPUs recommend
  arithmetic in 16 bits. It would take a tool on every machine that builds, or binaries in the
  repository, for a gain that no phone has shown here yet. To be weighed with a phone.
- **A reset of each command buffer** in place of its pool, which would save the emulator a trip to
  the host per frame. The makers of phone GPUs recommend the pool.
- **Frames handed over in transactions**, in hardware buffers of our own
  (`ASurfaceTransaction_setBuffer`), in place of a swapchain. A frame would go on the screen in one
  transaction with whatever moves along, and a window at rest could keep one image of its three.
  Tried on 2026-12-22 with the inbox below, thrown the same way, in turns with the swapchain: 207 ms
  of CPU a second against 35, and 12.9 frames shown a second against 21.2. The emulator's driver
  waits for the GPU inside each submission that signals a fence the system can follow, and what a
  thread waits for there counts as its CPU. Its swapchain has a way of its own that does not wait.
  A phone's driver has such fences too. To be weighed with a phone.

## Consequences

`examples/mail`, throwing its inbox at 3,000 points a second, on the Android 17 emulator (M4 host,
`ship`), five interleaved runs of 8 s, medians and ranges:

| | wgpu | Vulkan by hand |
| --- | ---: | ---: |
| Process CPU, ms a second | 194 (191 to 207) | 51 (47 to 64) |
| Memory, PSS, MB | 41.9 (41.9 to 42.1) | 33.3 (33.2 to 33.4) |
| APK, MB | 6.84 | 3.36 |

In 12 s it showed 135 frames where wgpu showed 108, one run each. SurfaceFlinger spends the same.
Cold starts are the same too: 712 against 728 ms, 32 of each, with ranges from 460 to 1,300.

Sampled, 2.4% of the process's CPU was in the app's library, about 0.9 ms for each second of motion.
Most of the rest was the emulator's driver reading answers from the host, 43% in one call,
`vkAcquireNextImageKHR`.

The heap was traced from the start (`heapprofd`). Of 21.6 MB, 1.26 are Aratu's and the app's. The
emulator's Vulkan driver holds 10.8, with a pipe of 4.7 to the host for each thread that calls it,
and its OpenGL driver 8.9, which the system opens in every app. With a thread for each window, every
return to the app added another pipe.

On its side, the compositor's record shows a buffer of 1080 by 2424 with no transform, composed by
the display's hardware.

The conformance cases pass turned all four ways on KosmicKrisp, lavapipe, SwiftShader and the
emulator's driver. Running them under the validation layer and on drivers that hand out memory as it
was found two mistakes: an atlas dropped when nothing in it changed, and texels past the shelves in
use that were never cleared, which a grown glyph blends with. The second is now a case for every
backend. A test changes the scene while copies keep the GPU late, and reads the frame drawn before.

It is some 2,500 lines more to keep, nearly all calls that Rust cannot check. The layer, the drivers
and the tests stand in for it: `sh crates/aratu-vulkan/test.sh`.

A device without Vulkan does not run the app. No phone's driver has been tried yet. The emulator's
got stuck when four tests made a device each at the same time, and there they run one by one.

## Prior Art

- [Handle device orientation with Vulkan
  pre-rotation](https://developer.android.com/games/optimize/vulkan-prerotation): what a frame that
  is not drawn as the panel stands may cost.

## References

- [ADR-0005](adr-0005-direct-metal-backend-on-apple-platforms.md),
  [ADR-0014](adr-0014-android-through-the-portable-path.md),
  [ADR-0033](adr-0033-an-android-shell-of-our-own.md),
  [ADR-0037](adr-0037-drawing-on-a-thread-apart-on-android.md),
  [ADR-0056](adr-0056-boxes-drawn-by-what-shows-of-them.md),
  [ADR-0057](adr-0057-the-drawing-thread-is-told-by-messages.md)
- `crates/aratu-vulkan`, `crates/aratu-shell/src/android/painter.rs`
