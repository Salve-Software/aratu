# ADR-0032: Screens in a stack, moved by one position

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.5

---

## Context

An app is several screens. Opening one slides it over the last, going back slides it away, and on
iOS a finger drags it. The framework had taps, presses and scrolling, but nothing followed a finger;
content could be mounted and unmounted (ADR-0013), but not leave with a motion; and Android's back
gesture was not heard at all.

A transition has to run at the display's rate while the screen that comes in is being built, and it
must be possible to interrupt it: a finger can grab a screen that is still arriving.

## Decision

**One position moves the whole stack.** `Stack<T>` holds the open screens, values of the app's own
type, and a number: 0 shows the first screen, 1 the second, and a transition is that number on its
way. Each screen derives from it how far it has slid in, how far aside the one above pushed it and
whether it is covered. A push and a pop aim a spring at another number, the finger sets it, and a
release hands its speed to the spring. Interrupting any of them is setting the number again.

**Screens stay mounted under others**, with their state and layout. A covered one is faded out:
the backends skip its layers, no pointer reaches it, and assistive technologies do not read it. A
screen is unmounted when it has finished leaving.

**A screen is a whole one by itself** (version 1.4). One with no size of its own is as large as the
stack, and one with no `background` has the color behind the app, from its `Config`. Before, a list
given as a screen had no height and showed nothing, and a screen without a color was see-through
while it slid. The root of the app takes the size of the window, and a screen of `tabs` that of the
tabs, for the same reason.

**Moving is not layout.** A screen is a pane (ADR-0012), and `slide` moves a pane by multiples of
its own size, so a transition writes the uniforms of its layers and places no node.

**A finger goes to the innermost element that follows its way.** `on_pan` names an axis. Past ten
points of travel, the elements under the pointer are asked from the inside out: a pan takes its
axis, and a scroll element takes its own unless it is at its end that way and a pan outside wants
it, as a sheet around a list does. Nothing painted over a scroll element lets a drag or a wheel
through to it.

**Going back asks what is in sight.** `on_back` registers what to do and when it applies, and the
last one mounted wins, among those in sight. A stack registers itself, and tells the content of each
screen whether that screen is on top through a context: `provide` and `context` carry a value from
a reactive scope to every scope inside it, however late it is made. Android's gesture and
button, VoiceOver's escape, a mouse's back button and Command-[ all arrive as `Input::Back`. The
shell tells the system when nothing is left to go back to, so Android shows its own animation
out of the app.

## Alternatives Considered

- **An animation per screen**, each with its progress. Interrupting a transition means stopping
  two or three of them together and starting them from where each was; with one number there is
  nothing to keep in step.
- **Unmounting covered screens** and building them again on the way back. It saves memory, but loses
  what the user typed and where they scrolled unless the app saves it, and builds a screen in the
  same frames as the transition.
- **`display: none` for covered screens.** It drops their glyphs and lays them out again when they
  return.
- **Snapshots of both screens**, moved as images. Cheap to move whatever the screen holds, but the
  screens are already layers, and a snapshot freezes what is animating in them.
- **A gesture arena** where recognizers compete, as in Flutter, or gestures composed by hand, as in
  React Native Gesture Handler. More general. Asking from the inside out settles the cases so far,
  and two fingers are not delivered yet.
- **Passing the way back down by hand** from each stack to what is inside it. Content mounted later,
  such as a row of a list, would have to remember to ask.

## Consequences

`examples/mail` opens and closes messages over an inbox of 1,000. Told frame by frame, on a MacBook
M4 (macOS 26.6.2, `--release`, 480 frames, two runs), main-thread work per frame was 61 to 65 µs p50
and 131 to 132 µs p99 at 120 Hz. The frames that build a message are above the 99th percentile and
are not broken down.

Checked on the iOS 27.0 simulator (tap, swipe back, keyboard, the answer typed and sent) and on the
Android 17 emulator (tap, the system's back inside the app and out of it, long press).

Since version 1.1 a transition is worked out when it starts and handed to the compositor on Apple
systems, where it goes on while the app is busy (ADR-0034). On Android a long task still stalls it.

Since version 1.2 the stack follows the system's back gesture while it is on its way: from API 34
the activity hears its start, progress and cancel (`OnBackAnimationCallback`), the app gets them as
`Input::BackPreview`, and the stack slides its top screen by the progress, from where it stood, and
springs it back if the gesture is cancelled; its end pops as before, from there. A test checks the
stack. On the Android 17 emulator the system sent the start, three progresses of 0 and the end, so
the screen moved only at the end there. It was not the injected touches, as was thought: that system
leaves the progress to the window of the app. Since 24 December it comes from the touches (ADR-0044,
version 2.0). A pan follows one finger. Opening a screen moves the focus of VoiceOver nowhere yet.

Since version 1.3 a stack takes all its screens at once with `set`, as `setViewControllers` does in
UIKit, and starts with several of them with `with_screens`. It compares them with the ones that are
open, and those that it finds again stay mounted. If the last one is new, it comes in over the one
that was on top, also when that one is to go, or the first one is replaced. If it was open already,
the one on top leaves from over it. No screen between them is seen. The one that was on top has
another place in the stack until the change is over, right under the new one or right over the one
that comes back, and the position says the rest, as before. A test makes 12 changes at random to
each of 300 stacks, some of them before the last one was over.

Since version 1.5 `current()` tells which screen is on top, and what reads it follows. An app needs
that for what comes in from elsewhere: a message for the chat that is open is read already, and has
to be no notification. `depth()` was all that could be asked, so two of three coding agents that
wrote such a chat (`bench/agents/crew.md`) kept a signal of their own beside the stack, to be set as
the screen opens and cleared as it closes.

## References

- [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md),
  [ADR-0013](adr-0013-mounting-after-the-screen-is-up.md), [ADR-0021](adr-0021-spring-motion.md),
  [ADR-0028](adr-0028-scale-and-rotation-as-a-layer-transform.md)
- `crates/aratu-ui/src/stack.rs`, `crates/aratu-ui/src/back.rs`,
  `crates/aratu-ui/src/host/gestures.rs`
