# ADR-0091: Fingers Heard by Who Does Not Have Them

**Status:** Accepted
**Date:** 2026-12-24
**Version:** 1.0

---

## Context

The gestures of Aratu decide among themselves: the innermost element that can follow a drag has it,
and a tap is one that did not move. An app with a gesture of its own had `on_touch`, which takes the
finger as it goes down (ADR-0084). That is right for a drawing. In a list it means that nothing
scrolls from there, so there was no way to write a tap that waits to see if a second one comes, a
swipe that has to go a certain way, or a drag that goes on along with the scrolling.

UIKit has recognizers that hear of the touches that a view gets, and cancel them for it once they
know. Compose has pointer events that go through all the elements, each of which may consume them.

## Decision

**An element can hear of a finger without having it.** `on_touch_within(handler)` is called for each
finger that goes down on the element or on what is in it, with each of its moves and as it lifts.
The elements are told from the innermost one out, and before scrolling and the other gestures look
at the same event.

**It takes the finger by returning `true`, at any moment.** What had it is cancelled: a list stops
where it is, `on_pan` and `on_touch` are told so, a button is let go of and gives no tap. At the end
of a touch that is how a tap is held back. An element keeps a finger until it lifts, and of two that
want it in the same event the innermost gets it.

**All that hear go on hearing.** `Touch::holder` tells each of them if nobody has the finger yet, if
the element has it, or if something else does, as a list that began to scroll. So a drag may go on
along with the scrolling, and one that waits for another to fail knows when it did not.

`Touch::in_window` is where the finger is in the window, for an element that the gesture moves.

## Alternatives Considered

- **Relations between gestures**, as `simultaneous` or `wait_for`. Each is a rule more in what
  decides, and a layer with its own gestures has its own list of them. With the events it can keep
  that list.
- **Two rounds, from the outside in and back**, as in Compose. The first is for who wants to be
  asked before the content. Nothing here has decided when the elements are told, and one farther out
  takes what the inner one leaves.
- **A finger that is given back.** A list would have to start in the middle of a drag, with the
  distance that it missed.
- **`on_touch` that takes the finger later.** It gets every point between two frames, for ink
  (ADR-0084), which costs the app a wake for each. Who listens gets one place in each frame, as what
  is dragged does.

## Consequences

- A move of a finger that scrolls a list takes 95 to 114 ns, and 146 to 150 when one element hears
  of it (1,000,000 moves, `--release`, MacBook M4). With no such element there is one look at a list
  that is empty.
- An element with the handler is found also where it draws nothing, as with any other gesture.
- A list that begins to scroll with a move is only told of in the next event, for the elements are
  asked before.
- What is over the app, as a sheet, is not in the page below, and neither are the handles of a
  selection. A finger there is not told to the page.
- A listener that takes a finger of a pinch ends the pinch, and the other finger may scroll.

## References

- [ADR-0045](adr-0045-fingers-pinches-and-an-element-that-enlarges.md),
  [ADR-0084](adr-0084-touches-as-they-come.md),
  [ADR-0087](adr-0087-drags-shared-by-a-list-and-what-is-around-it.md)
- `crates/aratu-ui/src/host/gestures/listeners.rs`, `crates/aratu-ui/src/tests/touch_listeners.rs`
