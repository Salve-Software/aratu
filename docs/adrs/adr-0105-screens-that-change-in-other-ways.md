# ADR-0105: Screens That Change in Other Ways Than Sliding

**Status:** Accepted
**Date:** 2026-12-25
**Version:** 1.0

---

## Context

A `Stack` slides its screens (ADR-0032), and had no way to do anything else. Android has no one
transition that every app has: many fade. Fragments often use `fade_in` and `fade_out` of the
system, both at once: the screen that comes takes 500 ms and slows down, and the one that goes takes
400 ms and speeds up.

An app that does so was recorded on the Android 17 emulator, and each frame taken apart into how much
it has of either screen. That gave more than the source says: the screen that comes is in front of the one
that goes in both directions, also when a screen closes. It matters. 200 ms after going back, the
screen below is 65% of the picture. Faded in under the one that leaves, it would be 16%.

What the stack has must stay: a change can be interrupted at any time, a finger moves it, and the
compositor plays it while the app sleeps (ADR-0034).

## Decision

**`Stack::transition` takes a `StackTransition`, which is only data**: the look of a screen `ahead`,
before it opens and after it closes, its look when `covered`, a shade for the one below, and how
long all takes. The two looks are the `Transition` that `show` and `each` have. Which side a screen
comes from is in its look, so there are two and not four. `slide()` is what the stack always did,
and the default, and `fade()` fades a screen in over the one below.

**The position still moves everything.** What a screen looks like is a function of the position, so
nothing else has to be kept in step, stopped or started.

**A spring moves the position, or a time for each side.** `enter` is of the screen that comes and
`exit` of the one that goes, whether a screen opens or closes. The position goes at a constant speed
for as long as the longer of the two, and each screen takes its own part of that time, along its own
curve.

**How a change began decides what the position means, until it is over**: opening, closing, or moved
by a finger. A screen that is closed on its way in goes back through what it already showed. A
finger is followed as far as it goes, with no curve, and a spring takes over where it lets go.

**`enters_in_front` puts the screen that comes over the one that goes on the way back too**, by the
order of the screens in the stack. It is the one that is touched from the first moment.

**What is under a screen gets no touches while they change**, with a shade or without one.

**`Curve` is a cubic Bézier of time**, as in CSS and in `CAMediaTimingFunction`. It knows nothing of
the stack. The quadratic curves of Android are two of them, exactly.

**`back_preview(false)` leaves the screen where it is until the system's back gesture ends**, as in
an Android app that has no animation for it.

## Alternatives Considered

- **Functions of the progress, given by the app.** They can do more, and are what a transition that
  follows the edge of a finger on Android needs. Two transitions could not be compared or named, and
  an app would write the same few by hand. They can come beside the data.
- **Four animations, as in `setCustomAnimations`**: to enter and to exit, each for both directions.
  A slide has to say four times where it goes, and an app that gets one wrong has a screen that jumps
  when it is interrupted.
- **The times of the other side for a screen that is interrupted.** Each screen would have to keep
  what it showed at that moment and go on from there. It is what Android does without keeping it, and
  the screen jumps.
- **A curve for the position itself.** One curve and one time are not enough for two screens that
  take 500 and 400 ms.
- **Opacities that make up for the order**, with the screen that goes always on top. The picture is
  the same only for screens with no transparent part, and the touches still go to the one that goes.
- **Time and curve in `Transition`.** Content that enters and leaves has a spring there, and nothing
  asked for more yet.

## Consequences

- A stack that slides opens a screen of 30 rows with as many instructions as before (521 thousand),
  works out where it goes with 2 % less (342 thousand) and draws a frame with 1 % less. To go back
  takes 10.5 thousand where it took 10.1. They are medians of 400 changes, in 5 rounds by turns, on
  a MacBook M4 (macOS 26.6.2, `ship`, 2026-12-25).
- A change that is interrupted plays its curves backwards: one that slowed down speeds up.
- Of a `Transition`, a stack ignores the height and the spring.
- A stack that takes another transition gives it to the screens that open from then on. Those that
  are mounted keep theirs.
- With `enters_in_front`, going back puts the layers of one screen over those of another, once.

## Prior Art

- [`FragmentTransaction.setCustomAnimations`](https://developer.android.com/reference/androidx/fragment/app/FragmentTransaction):
  an animation for the screen that comes and one for the screen that goes.
- [`cubic-bezier()`](https://www.w3.org/TR/css-easing-1/#cubic-bezier-easing-functions) in CSS.

## References

- [ADR-0021](adr-0021-spring-motion.md), [ADR-0032](adr-0032-screens-stacked-by-one-position.md),
  [ADR-0034](adr-0034-animations-baked-into-the-scene.md), [ADR-0081](adr-0081-elements-shared-by-screens.md)
- `crates/aratu-ui/src/stack/transition.rs`, `crates/aratu-ui/src/curve.rs`
