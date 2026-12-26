# ADR-0116: A Host That Rests, and Wakes the App

- **Status:** Accepted
- **Date:** 2026-12-26
- **Version:** 1.0

---

## Context

An app is called with each event and with each frame, and each call ends in a flush. The frame that
follows an event found everything flushed, and went through it all the same: 2,726 instructions on a
page at rest and 14,186 on one that shows 60 lists, on an M4.

What changed **between** the calls was not seen at all. UIKit tells the delegate of a `WKWebView`
that a page loaded, the app writes it to a signal, and nothing asks for a frame: the text came with
the next touch. The binding for React in the sibling project had to start an empty future after each
piece of JavaScript.

## Decision

**What may change the host says so by its type.** All of the crate reaches the host by `with`, which
gives `&mut Host`, or by `read`, which gives `&Host`. A use by `with` ends the rest of the host. The
third, `keeping_rest`, is for the few changes that a flush has nothing to do with, as handing over
to the shell what it asked for.

**A flush that finds the host at rest returns.** The host comes to rest as a flush ends, and knows
then until when: the next blink of a caret, the fade of a thumb, slots to give back. It does not
rest while a track moves a scroll, an image is on its way, or something is left to do.

**What ends the rest between two calls wakes the app**, once, by the `Waker` that the shell gave it.
The shell calls the app as for any other wake. It holds for signals, nodes changed by hand,
animations, timers and handlers of the way back, on every platform and with nothing to call.

**A flush settles what it starts.** What it tells the app at its end, as the position of a list that
got shorter, and what the app answers, are flushed again, up to eight times. An app that always
answers with another change is left alone until the next event.

## Alternatives Considered

- **An observer of the run loop**, which looks for changes before the thread sleeps, as SwiftUI and
  Core Animation do. It costs nothing where something changes. On Android its equal is an
  `IdleHandler`, and a view that animates keeps a barrier in the queue, so that none runs until it
  is still. Discarded, as apps there may come to live on the main thread.
- **A public function that asks for a frame.** Who forgets it has a screen that is late now and
  then.
- **A hook where effects run.** It misses nodes changed by hand, animations and timers.
- **A flag beside each mark of something to do.** There are more than a hundred, and the one that is
  forgotten shows as a screen that does not change. The type of the closure cannot be forgotten.

## Consequences

**Positive:**

- Instructions of a frame, before and after, on an M4 (`release`, 26 December 2026):

  | | before | after |
  |---|---|---|
  | page of 200 rows at rest | 2,726 | 690 |
  | page of 60 lists at rest | 14,186 | 1,830 |
  | page moved by a signal | 4,447 | 4,220 |
  | page dragged by a finger, with the event | 16,056 | 11,610 |
  | list dragged by a finger, with the event | 17,277 | 12,090 |

- Mounting a card costs the same, 7,860 instructions.

**Negative:**

- Each `with` has a test more, a load and a branch. A use that changes nothing, by `with`, costs a
  whole flush: `read` where it is enough.
- What changes through a `Cell` inside of the host, or in a thread local of its own, is not seen.
  Animations, timers and handlers of the way back say it by `rest::note_change`.
- A native view that asks for the frame of a node may wake the app for nothing.

The random tests hold it: where the host rests they flush all the same, and nothing may change.

## References

- `crates/aratu-ui/src/host/rest.rs`, `wishes.rs`, `flush.rs`, `crates/aratu-ui/src/screen.rs`
- ADR-0061: futures on the UI's thread, which wake in the same way
- ADR-0066: native views between the layers
- [`MessageQueue.IdleHandler`](https://developer.android.com/reference/android/os/MessageQueue.IdleHandler)
