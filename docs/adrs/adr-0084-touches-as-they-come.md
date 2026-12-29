# ADR-0084: Touches as they come, and frames as late as they can

**Status:** Accepted
**Date:** 2026-12-24, amended 2026-12-27
**Version:** 1.2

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

**What is dragged gets one place in each frame.** The points that come between two frames are kept,
finger by finger. A panel samples 60 to 240 times a second, at times of its own, and what followed
the last sample would go in uneven steps. So a finger is placed where it was at a moment that is as
far from one frame's to the next as the refreshes are: between two samples, or past the last one by
the time between samples at most. Android did the same for us while it held them.

**What draws the way of a finger gets every point.** An element with `on_touch` asks the shell to
follow its finger closely (`Cx::follow_closely`), and gets all points with their times, once a frame
(`App::traced`). On iOS they are the coalesced touches, in their precise places.

**A frame that follows a finger begins as late as it can.** Android 13 tells when the next frames
are collected. Such a frame begins before that by what a frame takes and 1 ms more, and there is one
for each collection. What a frame takes is known from the last 32, counted from when each was
planned to begin, since a thread may wake up late:

- What is drawn after a finger plans for the longest but one. What happens once, as a picture that
  has to grow, makes one frame late and not the next 32 earlier.
- What is dragged plans for the longest, for a refresh in which it stands still is seen. The finger
  is placed 7.5 ms before the collection, whenever the frame begins.

Frames that take over three quarters of a refresh begin with it, so that the two threads can work on
two of them. So do those that Vulkan draws, unless they draw after a finger, and all that follow no
finger (ADR-0043).

**A frame says which refresh it is for.** Android 13 numbers the times at which it collects frames.
It only counts the frames that carry such a number, and tells one that came late from the app from
one that the compositor held. A frame carries that of the next collection. The compositor then holds
it until its refresh, so a frame that is ready before the first numbered collection goes without,
and is seen a refresh sooner. Those of Vulkan go without too, for a swapchain takes no number.

**What changes out of sight waits.** Rows come into the scene an eighth of the window before they
show, in tiles of a quarter (ADR-0078). The frame that brought them drew all of that tile again, in
3 to 5 ms. Now it is drawn between two frames, unless it comes in sight first.

**On iOS 18 the app asks for its frames a refresh sooner**, with a `UIUpdateLink`, and only while a
finger is followed closely.

## Alternatives Considered

- **A frame at once, if the last one began long enough ago.** It changed nothing: the touches
  themselves came late.
- **A plan by the average frame.** 11 to 15 refreshes of 120 brought nothing new in a drag, since a
  thread wakes up a millisecond late now and then. Taking a frame that began late for one that
  missed its deadline lost the next one too.
- **Ink drawn in the buffer that is on the screen.** It saves the wait for the compositor, 5 ms or
  so. It takes a layer of its own, which may tear, and ink that is drawn twice.
- **Predicting where the finger goes**, as `MotionPredictor` and `predictedTouches` do. It hides one
  or two refreshes more, with ink where the finger never was, taken back in the next frame. A touch
  tells it since version 1.2, for the app to draw or not (ADR-0131).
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
| `examples/list` dragged, now | 15.0 | 14.8 | 14.9 |

- **A dragged list moves in every refresh**, but for one of 119 in three of nine drags of a second.
  It showed 60, 113 and 117 frames in a second. Its longest frame takes about 1 ms, from 3.3 to 5.2.
- Of that list, touches that come unheld are worth 8 ms, and frames that begin late 4.
- **The keyboard follows a finger better too.** Dragged down in 1.4 s, 3 and 7 frames had it and the
  content apart in two films, and now 1 of 30 and 2 of 40.
- **The app's thread wakes for each sample**, up to 240 times a second while a finger moves. That
  could not be measured: it takes 21 to 24 ms of processor time for a second of writing at 118 Hz,
  and took 22 to 26. All threads together take 134 to 150 ms, from 260 to 324, since less is drawn
  (ADR-0085).
- **The system counts our frames.** `dumpsys SurfaceFlinger --timestats` told of no frame that was
  for a refresh in 5.5 s of a list thrown at 120 Hz, and now of 904 and 907 in two runs. It has 71
  and 74 of them as late, all by the compositor. A touch shows as soon as before: after 14.3 to 16.0
  ms in four rounds with the numbers, and 14.6 to 15.0 without.
- **With Vulkan the thread that draws waits for the GPU** after each frame that follows closely, to
  learn when it was ready.
- **A frame that takes longer than the ones before it is late**, by one refresh.
- **A finger that stops at once is passed** by what it did in the time between two samples, for one
  frame or two.
- **Before Android 13** nobody tells when frames are collected. What follows closely begins with the
  refresh there.
- **On iOS** a touch shows 28.9 ms after it comes, on the simulator, which has 60 Hz and does not
  show frames sooner whatever is asked. No phone was at hand to see it.

## Prior Art

- [Aligned input events](https://developer.chrome.com/blog/aligning-input-events), by Dave Tapuska:
  input told once a frame, with all of its points for who draws them.
- [`Resampler`](https://android.googlesource.com/platform/frameworks/native/+/refs/heads/main/libs/input/Resampler.cpp)
  of Android: a finger placed between two samples, or a little past the last one.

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
