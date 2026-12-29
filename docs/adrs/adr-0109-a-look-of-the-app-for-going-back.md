# ADR-0109: A Look of the App for Going Back

**Status:** Accepted
**Date:** 2026-12-25
**Version:** 1.1, a page that shrinks is drawn once on Android

---

## Context

From Android 14 on, a finger that goes back from an edge moves the screen before it lets go. A
`Stack` did that with its transition (ADR-0032), or not at all (`back_preview(false)`, ADR-0105).
That is not enough to look like an app that has its own animation there. A transition is data about
one position. The look along the gesture also depends on the edge that it came from, on how far up
or down the finger went, and on whether it was let go.

One such look shrinks the screen to 84%, takes it aside and along with the finger, rounds its
corners by 24 points and darkens the one below by 70%. Once the finger lets go the screen fades out
in 180 ms. Aratu had no way to do two parts of it: a screen that follows the height of the finger,
and corners that grow while the screen moves.

What moves must stay cheap: no slot is written while a finger is followed, and the app sleeps for
what comes after it (ADR-0034).

## Decision

**`Stack::back_look` takes a function from a `BackGesture` to a `BackLook`**, beside the transition,
which goes on for all other changes. The gesture has its progress, its edge, how far down the finger
went and the size of the stack. The look has a scale, an offset, an opacity and a radius for each of
the two screens, and how dark it is over the one below and behind it.

**The function is asked once for each point of the gesture.** What moves the two screens needs the
answer over a dozen times, and gets the one that was given.

**The position of the stack stays while a look is shown.** What a screen looks like is then its look
and nothing else. Where the gesture ends with the screen closed, the position goes there at once.
`Stack::depth` is the new one from the moment the finger lets go, as for all that closes a screen.

**The rest of the way has one time and one curve**: 180 ms along (0.1, 0.1, 0, 1). Released,
`completion` goes from 0 to 1. Cancelled, the progress and the height go back to 0. One signal has
either, so both are played by the compositor.

**`None` leaves the screens still until the gesture ends**, and then they change by the transition.
It is the answer for some screens and not for others. A gesture that a button began, or that finds
the screen still on its way in, has no look either.

**What else changes the stack ends the gesture first.** Another gesture or a `push` in those 180 ms
finds the screen closed. Under a finger it finds the screen at rest, and the finger moves nothing
until it goes down again.

**The radius is a part of what moves a pane, and goes to the clip of its placement.** It is in a
track like the scale and the offset, and what scrolls in the screen is cut along it. A clip of 0
points is no clip, so a screen at rest is as it was.

**The shell tells the edge, and how far down the finger went.** On Android 17 it works the height
out from the touches, as it does the progress.

## Alternatives Considered

- **More in `StackTransition`**: a radius, a shade behind, and a part that follows the height. Each
  app would find something else missing, and what is there for all could not be tested apart.
- **A function that is asked when the gesture begins and returns another.** Whether there is a look
  would be known at once. A plain look would need two closures, one of them in a box.
- **The radius as the style of the box of the screen.** It writes a slot in each frame, has no place
  in a track, and cuts nothing of what is in the screen.
- **An opacity for the screen below, over black.** The layers of a screen fade one by one here, and
  what is under each of them would show. A shade is one box and looks the same.
- **A clip of the screen from the start of the gesture to its end, also with a radius of 0.**
  Nothing is seen of it, and it is one more thing for the backends to follow.

## Consequences

- A point of the gesture takes 30.5 thousand instructions with a look, where the slide takes 18.7,
  and the track of what comes after it 385 thousand where it takes 376. What moves without a radius
  costs what it did, 451 instructions in a frame for one of 1,000 rows. They are medians of what the
  tests count for two screens with 40 rows, on a MacBook M4 (macOS 26.6.2, `release`, 2026-12-25).
- **On Android a page that shrinks under a finger is drawn as the gesture begins, and then only its
  corners are**, for the compositor scales what it has (ADR-0078, version 1.8). The first frame
  draws 1.06 of a window of 1080×2424, for 0.78 ms on the M4, and the two that follow 0.64 and 0.21
  of it, as the corners come. From then on they take 0.01 to 0.06 of it, 0.1 ms a frame. With a
  radius that stays the same the first frame draws 1.71 windows, and two of the 30 that follow 0.02.
  Nothing is drawn while the finger holds still, and 0.02 of a window in all once it let go. In
  version 1.0 each frame drew 0.33 to 0.97 of a window. `shrinking.rs` keeps the counts from
  growing.
- A stack with a look has one box more, behind its first screen. It is not drawn at rest.
- When the finger lets go the app is asked about twenty times at once, for the steps of the track.
- What a function reads besides the gesture is not followed: it is asked again at the next point.
- Elements that two screens share do not fly along a look. An app that wants that gives `None`
  there.

## Prior Art

- [`BackEvent`](https://developer.android.com/reference/android/window/BackEvent) and
  [Predictive back](https://developer.android.com/design/ui/mobile/guides/patterns/predictive-back):
  what Android tells of the gesture, and the looks that its own screens have.

## References

- [ADR-0032](adr-0032-screens-stacked-by-one-position.md),
  [ADR-0034](adr-0034-animations-baked-into-the-scene.md),
  [ADR-0078](adr-0078-android-screens-as-surfaces.md),
  [ADR-0105](adr-0105-screens-that-change-in-other-ways.md)
- `crates/aratu-ui/src/stack/back_look.rs`, `crates/aratu-ui/src/stack/back_gesture.rs`,
  `crates/aratu-surfaces/tests/surfaces/shrinking.rs`
