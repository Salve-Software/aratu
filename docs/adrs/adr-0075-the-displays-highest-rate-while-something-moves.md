# ADR-0075: The display's highest rate, while something moves

**Status:** Accepted
**Date:** 2026-12-23
**Version:** 1.0

---

## Context

The displays of phones show 90 to 144 frames a second, and the simulator of iOS and the emulator of
Android show 60 unless they are told otherwise. What was measured on them was judged by the 16.7 ms
of a frame at 60 Hz, and nobody saw that on Android the apps never went past it.

On iOS an app gets 120 Hz with a key in its `Info.plist` and the range of its display link, and had
both. On Android the system holds an app to 60 Hz on many phones, whatever the display can do,
until the window with the focus asks for a rate of its own.

With the emulator's display at 120 Hz (`-vsync-rate 120`) an empty change of the suite
xplat-benchmarks took Aratu 16.7 ms, two refreshes, with 0.1 ms of work in it.

## Decision

**A frame has 8.33 ms**, on every platform. That is what a measurement is judged by, also where the
display shows fewer.

**Android: ask while something moves.** The render thread asks for the highest rate that the display
has at its current size (`ANativeWindow_setFrameRate`):

- as a finger goes down, before anything moves by it, and while it moves
- when a frame of the app says that another follows, as in an animation or a slide of the keyboard
- while it plays tracks by itself, with no frame of the app

Half a second after the last of these it asks for none, and the system chooses again.

**The views do not vote.** The view system also votes for the surface of the window, by category.
With its category at "no preference" the compositor discards the rate along with it, about a second
after the window opens. `Window.setFrameRatePowerSavingsBalanced(false)`, from Android 15 on, turns
that vote off.

**A slide of the keyboard counts by the refreshes it sees.** Its frames are timed by the length of a
refresh, which gets shorter on the way if the slide itself wakes the display.

## Alternatives Considered

- **`preferredRefreshRate` or `preferredDisplayModeId` of the window.** It stays for as long as the
  window has the focus, also with nothing moving.
- **Asking once and for all.** The compositor counts a surface with a rate of its own as active even
  if it is still, and keeps the display fast for it.
- **Raising the rate at every frame.** A caret that blinks would hold the display at 120 Hz.
- **Asking from the app's thread.** It does not know when the render thread plays an animation.

## Consequences

Emulator with Android 17, a display of 120 Hz, xplat-benchmarks, sizes S. Time from a request to the
frame after it, medians of 7 to 9:

| | Before | After |
| --- | ---: | ---: |
| A tree | 16.5 | 8.0 |
| A narrower page | 16.2 | 8.4 |
| Another style for every element | 16.4 | 8.3 |

The keyboard stays with the content as before. 40 random taps in and out of the fields of `form`, by
the compositor's own trace: with the frame made for it in 292 of 302 passes at 120 Hz, and in 124 of
128 at 60. The rest is the emulator's, as in ADR-0044.

- It costs battery while something moves. A limit that the user sets and the battery saver go before
  the app's wish.
- A native view inside the app no longer votes by itself. A finger on it raises the rate as on any
  other element, but what it moves after the finger is gone has half a second of it.
- Not seen on a phone, where the rate also depends on the maker.

## Prior Art

- [Optimizing the Metal pipeline to maintain 120 FPS in GPUI](https://zed.dev/blog/120fps), by Zed:
  frames drawn again for a second after the last input, for the display not to slow down. On Android
  it is enough to ask.

## References

- [ADR-0033](adr-0033-an-android-shell-of-our-own.md),
  [ADR-0037](adr-0037-drawing-on-a-thread-apart-on-android.md),
  [ADR-0044](adr-0044-the-screen-and-the-keyboard-together.md)
- `crates/aratu-shell/src/android/painter/frame_rate.rs`
- [`ANativeWindow_setFrameRate`](https://developer.android.com/ndk/reference/group/a-native-window),
  [`RefreshRateSelector.cpp`](https://android.googlesource.com/platform/frameworks/native/+/refs/heads/main/services/surfaceflinger/Scheduler/RefreshRateSelector.cpp)
