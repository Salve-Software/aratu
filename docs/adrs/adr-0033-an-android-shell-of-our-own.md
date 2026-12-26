# ADR-0033: An Android shell of our own

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.7

---

## Context

On Android the shell ran on winit (ADR-0014), inside an activity of ours (ADR-0030). Going back from
the first screen and opening the app again showed a blank window. Android keeps the process when it
destroys an activity, and `NativeActivity` waits, on the thread that draws the system's UI, for the
native code to return. winit's event loop does not return when the activity goes, so that thread
stopped for good; and winit makes only one event loop per process, so a second activity would have
none.

winit also has no vsync on Android: a frame was asked for with `request_redraw` and paced by the
swapchain blocking.

## Decision

`crates/aratu-shell/src/android.rs` has the loop. It polled the activity through `android-activity`,
which winit used underneath, and since version 1.7 a looper of the system gives it turns (ADR-0117).

- **The loop ends with the activity**, and drops the renderer. The next activity in the process
  starts on a thread of its own, with an app of its own: the UI host lives in thread locals.
- **A frame per vsync.** `aratu_android::Choreographer` asks `AChoreographer` for one tick when a
  frame is wanted, and for none while nothing changes. The first frame of a window does not wait
  for a tick, nor does one the system asks for, as in a rotation.
- **Input comes from the system as it is**: the fingers, the wheel, and the keys of a hardware
  keyboard through its character map, with dead keys. What the shell does not use goes back to the
  system, such as the volume keys. It came from the activity's queue until version 1.7, and comes
  from a view since (ADR-0117).
- **The input method, the edges and the way back** come from the Java side as before (ADR-0030).
- **The window covers the display**, the camera cutout included; the safe area tells where the
  cutout is.
- **The GPU opens ahead of the window.** A thread started with the loop makes the device and the
  pipelines (`aratu_wgpu::Prepared`) while the system makes the window and the app builds its
  screen. Vulkan alone is asked for; OpenGL is started only when there is no Vulkan. When the
  system takes the surface back, the device stays, with the scene's buffers and textures, and the
  next window takes only a new surface. A device the system took back is noticed and made again.
- **The GPU opens with the process** (version 1.4). `AratuApplication`, which the manifest names and
  the system makes before any activity, loads the library and starts the thread that draws, and the
  first activity takes it. Nothing is started in a process that is not for something to show. An
  app with an application of its own calls the same from there, or goes without. Since version 1.5
  the library is loaded on a thread, and the main one goes on to the activity.
- **The first frame is drawn before there is a window** (version 1.5). The app is mounted when the
  activity resumes, after it got its saved state back, for the size and the edges that
  `getCurrentWindowMetrics` gives. The thread that draws has made the memory for a window of tiles
  by then, and draws the frame (ADR-0078). When the window comes, the frame only has to be shown. If
  it is another than the one expected, the app is laid out again. Native views wait for the window.
- **And it is shown before there is one** (version 1.6), from Android 14 on, in surfaces that are on
  no screen. The compositor takes 14 to 16 ms to get to know the buffers of a frame, on the
  emulator, and is through with them as the window comes. The surfaces are then put in it, all by
  the one that holds them. What is drawn after that frame and before the window waits for it.

Since version 1.1 the loop's thread no longer draws: it hands the scene to another (ADR-0037). Since
version 1.2 that thread also gets the GPU ready, with a Vulkan backend of our own (ADR-0039).

winit stays on the desktop and is no longer built for Android.

## Alternatives Considered

- **Exiting the process when the activity ends.** One line. It takes down whatever else runs in the
  process, and an app that embeds an Aratu screen would die with it.
- **A patched winit.** Its loop could return on `Destroy` and start again, but the vsync, the safe
  area, the keyboard and the way back are already outside it: what was left of it here was the
  window handle and the translation of touches.
- **`GameActivity`.** As in ADR-0030: an AAR and Gradle for what the glue already gives.
- **Touches delivered by Java.** They let a view tree see them first, at the cost of a call through
  JNI per event. The input queue stayed until there was a reason to pay it, which came with version
  1.7: a touch takes 0.1 ms to reach the app either way (ADR-0117).
- **Mounting while the window is made, when Vulkan drew** (version 1.3). Mounting left the way to the
  first frame, and making the swapchain, 30 to 50 ms on the emulator, took its place: 30 cold starts
  of each in turns gave 226 ms with it and 218 without. Surfaces have no swapchain, and version 1.5
  does it.
- **The GPU opened as the class of the activity loads** (version 1.4), with no line in the manifest.
  The system makes the application 25 to 60 ms before that.

## Consequences

`examples/mail`, on the Android 17 emulator on a MacBook M4, medians and ranges:

| Measure | winit | Own loop | With the GPU ahead |
| --- | ---: | ---: | ---: |
| First frame presented, from the system's start of the activity | 1,116 (965 to 1,335) ms | 1,031 (823 to 1,194) ms | 621 (552 to 956) ms |
| Surface and first frame on coming back, three times each | | 202, 278 and 417 ms | 27, 63 and 80 ms |
| Process CPU for six flings of the inbox, two rounds | 2,370 and 2,450 ms | 1,940 and 1,950 ms | |

The first two columns ran interleaved (15 starts each), and the third against the second in another
run, where the second had 975 (806 to 1,144) ms (10 starts each). Builds were `--release`, and
`ship` for the CPU. The first frame was timed by the device's log. `am start -W` does not compare
the two: winit told the system the window was drawn before drawing it. An emulator's Vulkan goes
through the host, so these are not a phone's numbers.

Checked on the Android 17 emulator: leaving by going back and opening again in the same process,
going to the home screen and returning with the screen that was open, typing with the keyboard
following, turning to landscape and back.

Since version 1.3 the window tells the system it was drawn once the compositor took its first frame
(`surfaceRedrawNeededAsync`), or after 2 s: it told so as soon as Java had drawn its empty views,
40 to 135 ms before Aratu's frame, so what the system shows while an app starts went away early, and
`am start -W` stopped short of the frame. What the system offers to save and its warning that memory
is low reach the app (ADR-0047); a process in the background keeps its GPU memory.

With the GPU opened with the process (version 1.4) the inbox starts in 213 ms where it took 258, and
in 184 where it took 220, medians of 16 starts of each build in turns on the same emulator, `am start
-W`. In the second run the same inbox in Views took 218. The surface is made without asking which
formats it takes, for every window of Android takes the one it is drawn in (`swapchain.cpp`, from
Android 11 to `main`); the two calls took 20 ms of the 67 that getting the window ready did.

With the first frame drawn before the window (version 1.5), two builds beside each other, in turns:

| Start of the inbox, `am start -W`, ms | Before | After | Difference |
| --- | ---: | ---: | ---: |
| Buffers made while the activity starts, 155 of each | 105 to 130 | 97 to 123 | -3.0 ± 1.8 |
| The app mounted and drawn before the window, 30 of each | 131 | 114 | -15.8 ± 3.6 |
| Four buffers and the library on a thread, 70 of each | 85 | 80 | -4 ± 2.4 |

With the first frame shown off the screen (version 1.6), 32 starts of each in turns, `am start -W`
had a median of 86 ms and not 92, and a mean of 87.0 and not 96.8. In 20 traced ones the system was
told that the window is drawn after 103 ms and not 116. The surface that holds the others stays
between them and the window, and the thread that draws is known to Java from the start.

From the binding of the process to the first frame on its way to the screen, medians of 7 and 8
traced starts: 84 ms before, 67 after, and 111 for the same inbox in Views. The size and the edges
that were expected were those that came in portrait, in both landscapes, and with three buttons for
the navigation. In a part of the screen they were not tried.

## References

- [ADR-0014](adr-0014-android-through-the-portable-path.md),
  [ADR-0030](adr-0030-an-activity-of-our-own-on-android.md),
  [ADR-0117](adr-0117-an-app-inside-of-any-activity.md)
- `crates/aratu-shell/src/android.rs`, `crates/aratu-android/src/choreographer.rs`
