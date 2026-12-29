# ADR-0131: A line that ends at the finger

**Status:** Accepted
**Date:** 2026-12-27
**Version:** 1.0

---

## Context

What a finger draws is seen 14 to 15 ms after the touch, on the Android emulator at 120 Hz
(ADR-0084). What is left of that is the time of the compositor and of the screen, and no app can
shorten it. A finger that writes goes 300 to 700 points a second, so the line ends 4 to 9 points
behind it, and twice as far at 60 Hz.

UIKit (`predictedTouches`), Android 14 (`MotionPredictor`) and browsers (`getPredictedEvents`) tell
an app where a finger will be. ADR-0084 left that for later, as an option of `on_touch`.

## Decision

**`Touch` tells where the finger will be as the frame shows**, in `ahead`. An app draws its line up
to there, and keeps only `at`. In the next frame the line has the place that the finger was at, and
another end. Nothing else goes ahead: a list, a slider or a pan is where the finger was.

**It is the curve through the last 45 ms**, a parabola by least squares that goes through the newest
place. The finger is told at 85% of the way that is left, and at most 20 ms ahead. All of the way
goes past the corners of letters, and further ahead a parabola says little of a hand.

**It is as far ahead as the frame.** Android 13 tells when a frame will be presented, and so does
iOS 18 (`UIUpdateInfo`). Where nobody tells, as with a mouse, `ahead` is `at`.

**A finger that stops is told where it is.** No touch comes from one that rests, so the line would
keep an end where the finger never was. The handler is called again for the next frames, with the
same `at`. It goes on ahead for as long as one place may be late, 1.2 times what is between two of
them, and then comes back.

## Alternatives Considered

- **What the systems predict.** Each looks as far ahead as it wants, Android's needs Android 14, and
  neither runs in a test without a phone.
- **A Kalman filter**, as in Chrome. It has a speed and a bend too, and settings for the noise of a
  panel that differ from phone to phone.
- **A canvas that does it by itself.** It does not know which of its lines belongs to a finger.
- **Lists too.** They would go on by themselves after a finger that turns or stops, over all of the
  screen and not at the end of a line.

## Consequences

No phone was at hand. The hand is simulated: strokes whose speeds are lognormal, as the kinematic
theory of handwriting has them, up to 760 points a second, with a noise of 0.2 points. How far the
end of the line is from the finger as the frame shows, in points, and how far beside any place that
the finger goes through:

| | Without, half of the frames | 9 of 10 | With, half | 9 of 10 | Beside, 9 of 10 | 99 of 100 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 120 Hz, a finger sampled at 120 Hz | 4.5 | 9.0 | 1.0 | 2.0 | 1.3 | 2.4 |
| 120 Hz, at 240 Hz | 3.8 | 7.6 | 0.9 | 1.7 | 1.1 | 2.0 |
| 120 Hz, at 60 Hz | 5.8 | 11.8 | 1.6 | 4.1 | 1.7 | 2.9 |
| 60 Hz, at 120 Hz | 6.9 | 13.6 | 2.3 | 5.2 | 1.6 | 2.9 |
| 60 Hz, at 60 Hz | 8.2 | 16.4 | 3.6 | 8.2 | 1.8 | 3.0 |

- **At a sharp corner the line goes past it**, by 2 to 3 points in one of a hundred frames, and is
  taken back in the next. A line is some 3 points wide.
- **A handler is called without a new point.** One that counts its calls, or keeps `at` each time,
  has the same place twice.
- On iOS 17 and on Android 11 and 12 the line ends where it did.
- A finger that no `on_touch` has costs nothing. A frame asks once whether there is one ahead.

## Prior Art

- [`predictedTouches(for:)`](<https://developer.apple.com/documentation/uikit/uievent/predictedtouches(for:)>)
  of UIKit,
  [`MotionPredictor`](https://developer.android.com/reference/android/view/MotionPredictor) of
  Android and [`getPredictedEvents()`](https://w3c.github.io/pointerevents/) on the web: where a
  finger will be, told apart from where it was.
- [The Kalman filter of Chromium](https://chromium.googlesource.com/chromium/src/+/HEAD/ui/base/prediction/kalman_predictor.cc),
  one of the alternatives above.

## References

- [ADR-0084](adr-0084-touches-as-they-come.md), [ADR-0085](adr-0085-drawings-by-the-app.md)
- `crates/aratu-ui/src/host/gestures/lead.rs`, `crates/aratu-shell/src/frame_pacer.rs`,
  `crates/aratu-metal/src/uikit/pen.rs`, `examples/samples/src/samples/ink.rs`
- `AChoreographerFrameCallbackData_getFrameTimelineExpectedPresentationTimeNanos` and
  `UIUpdateInfo.estimatedPresentationTime` in the documentation of Android and Apple
