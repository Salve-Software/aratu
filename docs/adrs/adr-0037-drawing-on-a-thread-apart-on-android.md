# ADR-0037: Drawing on a thread apart on Android

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.4

---

## Context

On Apple systems Core Animation takes layers along their tracks in another process, whatever the app
does (ADR-0034, ADR-0036). On Android the app's own thread drew every frame: it asked for a surface,
encoded and presented. An app held for 200 ms, by a large answer to parse or a slow callback,
stopped the list under the finger and the screen that was sliding in. Android's `RenderThread` plays
only what Views tell it of, and a `RecyclerView` or a `LazyColumn` scrolls on the main thread.

## Decision

**The app tells the scene, and another thread draws it.** `Painter`, in `aratu-shell`, is the
`WindowRenderer` the app's session sees. Its `sync` puts what changed in a message, and its
`present` wakes the thread, which alone calls the GPU (ADR-0057). Until version 1.2 `sync` wrote the
changes into the GPU's buffers itself, under a lock that the drawing thread held while it encoded.
The surface belongs to the thread, so waiting for a free buffer never holds the app.

**The renderer keeps the tracks.** A sync leaves each layer's place and track in `QuadRenderer`,
which works out where the layers are at the moment it draws. A frame needs nothing from the scene,
so the thread can draw as many as it wants from one sync.

**The thread has a vsync of its own.** While some layer follows a track it asks its `Choreographer`
for every refresh. Otherwise it sleeps, and draws what the app brings when it comes. A loop is a track
that repeats (ADR-0034): the thread goes on until something changes or the window goes, and the app
sleeps.

**One frame for each refresh.** When the app asked for a refresh too, the thread waits up to 4 ms
for the app's frame before drawing without it. If the app's frame comes later still, the thread
leaves out its own next one, so that frames do not pile up before the display.

**The thread outlives the window.** When the system takes the surface back, the app's thread waits
for the drawing one to let go of it. The device, the buffers and the textures stay for the next
window (ADR-0033). Until version 1.1 the thread ended with the window and another started with the
next (ADR-0039). A frame the system waits for, as in a rotation, is waited for as well. While the
sizes of the surface and of the last sync differ nothing is drawn.

**Both threads run ahead of the others** (version 1.3). They have a niceness of -10, as the system
gives the main thread of the app in front and its own thread that draws, and that of the app has 0
while the app is out of sight. Linux gives a new thread the niceness of the one that starts it. The
app's thread asks for 0 instead (`SCHED_RESET_ON_FORK`), so images are decoded, and work of the app
is done, behind what draws. The thread that draws ahead has -2, as the system's helpers.

## Alternatives Considered

- **A copy of what changed, sent to the thread.** The drawing thread would own every buffer and no
  lock would be needed, at the cost of a second copy of each change and of the memory to hold it.
  The lock is taken once a frame by each side, for as long as it takes to encode. Done since
  version 1.2: what the app spent in the driver was not the lock but the calls (ADR-0057).
- **`SurfaceControl` transactions**, a system layer for each scene layer, moved by the compositor.
  The app would still have to send the position on every frame: `ASurfaceTransaction` has no
  animations.
- **The same thread on Apple systems**, for the scenes that go to Metal. The compositor already
  moves the calm ones, and the busy ones change on every frame anyway. It can come later, since
  `Painter` needs from a backend only what `QuadRenderer` has.
- **One priority for all threads**, until version 1.3. With eight threads busy in the app, 135 and
  125 intervals between frames had medians of 40 and 44 ms without and with a higher one: there was
  no gain on the emulator when each frame went to the host's GPU. The processor draws since
  (ADR-0078).

## Consequences

On the Android 17 emulator (MacBook M4 host, `ship`), `examples/mail` was made to stop for 200 ms
out of every 500 and its inbox was thrown. Recorded at 30 frames a second at most:

| | Frames shown while the list moved | Longest pause |
| --- | ---: | ---: |
| One thread | 7 in 1,161 ms, 7 in 755, 8 in 638, 8 in 638 | 290 ms |
| Drawing apart | 37 in 1,567 ms, 61 in 4,367 ms | 400 ms |

The longest pause of the second row is between two flings, or when the app was held as the finger
let go: the glide is worked out by the app.

With nothing holding the app, the two are alike: 2,220 (2,170 to 2,270) against 2,260 (2,240 to
2,280) ms of process CPU for six flings, and starts within the same range.

Memory grew by 4 MB (34.5 against 30.4 MB of PSS), in the native heap: the emulator's Vulkan driver
keeps a stream to the host for each thread that calls it. Since version 1.2 only one does.

With the higher priorities of version 1.3 the two threads wait less for a processor. A list was
thrown at 120 Hz in an app with six more threads that never rest, on the four processors of the
emulator. Medians of four rounds of 2 s, in turns, before and after:

| | Waiting, ms in a second | The wait that 99% of them do not pass, ms |
| --- | ---: | ---: |
| The app's thread | 56.2 → 22.5 | 3.6 → 1.5 |
| The one that draws | 27.3 → 23.3 | 2.4 → 0.7 |

Both versions showed 120 frames a second, as each took 1 ms or so.

Leaving and coming back in the middle of a fling, three times, turning to landscape and back, and
going back out of the app and opening it again went well in the same process.

A change made while a layer moves shows with the next frame, as before. A finger that drags still
waits for the app: only what is known ahead is free of it.

## Prior Art

- [Inside look at modern web browser, part 4](https://developer.chrome.com/blog/inside-browser-part4),
  by Mariko Kosaka: a thread that goes on making frames without the one that runs the page.

## References

- [ADR-0033](adr-0033-an-android-shell-of-our-own.md),
  [ADR-0034](adr-0034-animations-baked-into-the-scene.md),
  [ADR-0036](adr-0036-coasting-told-ahead.md)
- [ADR-0039](adr-0039-vulkan-by-hand-on-android.md),
  [ADR-0057](adr-0057-the-drawing-thread-is-told-by-messages.md)
- `crates/aratu-android/src/threads.rs`
- `crates/aratu-shell/src/android/painter.rs`, `crates/aratu-vulkan/src/quads.rs`
