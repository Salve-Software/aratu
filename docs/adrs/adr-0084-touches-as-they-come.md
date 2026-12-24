# ADR-0084: Touches as they come, and frames as late as they can

**Status:** Accepted
**Date:** 2026-12-24
**Version:** 1.0

---

## Context

What follows a finger is behind it by the time that a touch takes to the screen. Writing shows it
the most, for the ink ends a little before the finger. In `examples/drawing`, on the Android
emulator at 120 Hz, a touch was on the screen 26 to 31 ms after the app had it: more than three
refreshes. A list that was dragged took as long.

A trace of the system told where they went:

- **Java holds the moves of a finger until the next refresh**, and gives them to the window
  together. They were with our thread 0.3 ms after its frame had begun, so each frame had the
  touches of the refresh before.
- **A frame waits for the compositor**, which collects at a fixed point of each refresh. One that
  begins with the refresh is ready within 1 ms, and then grows old for most of the next 8.
- **The rest is the screen's**, and the same for every app.

UIKit gives an app the touches right before a frame, and the points in between only if it asks.

## Decision

**Touches come one by one.** The window asks Android for them unbuffered, as browsers do. A native
view on the screen is written for one event a refresh, so while it is touched they are held again.

**What only moves gets one place in each frame.** The points that come between two frames are kept,
finger by finger. A panel samples 60 to 240 times a second, at times of its own, and what followed
the last sample would go in uneven steps. So a finger is placed where it was 5 ms before the
refresh, between two samples or past the last one, by three quarters of the time between samples at
most. Android did the same for us while it held them.

**What draws the way of a finger gets every point.** An element with `on_touch` asks the shell to
follow its finger closely (`Cx::follow_closely`), and gets all points with their times, once a frame
(`App::traced`). On iOS they are the coalesced touches, in their precise places.

**A frame that follows closely begins as late as it can.** Android 13 tells when the next frames are
collected. Such a frame begins before that by what a frame takes and 1 ms more. What it takes is the
longest of the last ones, with the GPU's part, and an eighth of the difference is forgotten with
each shorter one. There is one frame for each collection: two would leave a buffer in the queue, and
all the ones behind it a refresh late.

All other frames begin with the refresh (ADR-0043). They have more to do and less to win: a row that
comes into sight takes longer than the frames before it, and a late frame is a jump.

**On iOS 18 the app asks for its frames a refresh sooner**, with a `UIUpdateLink`, and only while a
finger is followed closely.

## Alternatives Considered

- **A frame at once, if the last one began long enough ago.** It changed nothing: the touches
  themselves came late.
- **Ink drawn in the buffer that is on the screen.** It saves the wait for the compositor, 5 ms or
  so. It takes a layer of its own, which may tear, and ink that is drawn twice.
- **Predicting where the finger goes**, as `MotionPredictor` and `predictedTouches` do. It hides one
  or two refreshes more, with ink where the finger never was, taken back in the next frame. It could
  be an option of `on_touch`.
- **`UIUpdateLink` that hands touches over late.** Only those of a Pencil. And asking for continuous
  updates while a touch is handled ends the app inside of UIKit, on iOS 27.0.

## Consequences

Android 17 emulator on a MacBook M4, 120 Hz, `--release`. Milliseconds from the touch coming to the
app until the refresh that shows it, medians, for a finger sampled at three rates and drawn with
three rounds in turns:

| | 59 Hz | 118 Hz | 237 Hz |
| --- | ---: | ---: | ---: |
| A `View` with a `Path` | 40.9 | 39.9 | 39.8 |
| The same one, asking for 120 Hz | 31.2 | 18.6 | 18.1 |
| `examples/drawing`, before | 31.0 | 26.2 | 26.0 |
| `examples/drawing`, now | 13.8 | 15.0 | 15.5 |
| `examples/list` dragged, before | 31.0 | 26.8 | 26.2 |
| `examples/list` dragged, now | 19.1 | 18.5 | 18.8 |

- **A dragged list shows 120 or 121 frames in a second**, at any of the rates. It showed 60, 113 and
  117.
- **The keyboard follows a finger better too.** Dragged down in 1.4 s, 3 and 7 frames had it and the
  content apart in two films, and now 1 of 30 and 2 of 40.
- **The app's thread wakes for each sample**, up to 240 times a second while a finger moves. That
  could not be measured: it takes 21 to 24 ms of processor time for a second of writing at 118 Hz,
  and took 22 to 26. All threads together take 134 to 150 ms, from 260 to 324, since less is drawn
  (ADR-0085).
- **With Vulkan the thread that draws waits for the GPU** after each frame that follows closely, to
  learn when it was ready.
- **A frame that takes longer than the ones before it is late**, by one refresh.
- **Before Android 13** nobody tells when frames are collected. What follows closely begins with the
  refresh there.
- **On iOS** a touch shows 28.9 ms after it comes, on the simulator, which has 60 Hz and does not
  show frames sooner whatever is asked. No phone was at hand to see it.

## References

- [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md),
  [ADR-0043](adr-0043-a-frame-at-once-after-a-rest.md),
  [ADR-0044](adr-0044-the-screen-and-the-keyboard-together.md),
  [ADR-0078](adr-0078-android-screens-as-surfaces.md),
  [ADR-0085](adr-0085-drawings-by-the-app.md)
- `crates/aratu-shell/src/{finger_trails,frame_pacer}.rs`,
  `crates/aratu-shell/src/android/frames.rs`, `crates/aratu-android/src/choreographer.rs`,
  `crates/aratu-metal/src/uikit/pen.rs`
- `View.requestUnbufferedDispatch`, `AChoreographer_postVsyncCallback` and
  `UIUpdateLink.wantsImmediatePresentation` in the documentation of Android and Apple
