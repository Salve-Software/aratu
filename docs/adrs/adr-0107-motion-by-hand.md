# ADR-0107: Motion by Hand

**Status:** Accepted
**Date:** 2026-12-25, amended 2026-12-27
**Version:** 1.1

---

## Context

An animation of Aratu is a signal that changes with time, and what reads it. Where all that reads it
are the places of elements, the whole way is worked out when it begins and the compositor plays it
while the app sleeps (ADR-0034). An element that is changed by hand (ADR-0088) had no part in this:
`Node::set_offset` takes a number, so what animates a `Node` had to call it in each frame.

UIKit and Android animate in that way, by blocks and by `ViewPropertyAnimator`: a view goes from how
it looks to another look, in some time and along a curve or by a spring, and tells the app how it
ended. An example app of a framework that does the same has 14 uses, each of one view and of one or
two parts of it, for 0.08 to 0.8 s. Half of them are a row that shrinks while it is pressed and
springs back. A slow frame of the app shows in all of them.

## Decision

**What sets how a `Node` looks or moves takes a value, a signal or a closure**: the color, the
background, the border and the radius, the offset, the opacity, the scale and the rotation. It is
what descriptions take already, so there is no other kind of animation, and all that ADR-0034 says
holds for nodes.

**Each part follows what it was given last.** A scale that is set again ends what moved the scale
before, and the opacity goes on with its own. So a part has an effect of its own, where a
description has one for all that moves an element. The effect belongs to the node and not to who set
it (ADR-0088), and ends with it, or when it is described again.

**`animate` takes a signal to a value at a `Pace`**: some seconds, in which it slows down to the
end, seconds and a `Curve` (ADR-0105), or a spring. It gives an `Animation`, a number that can be
kept, copied or forgotten. `on_end` hears once how it ended, after the last value is in place:
`Finished`, or `Interrupted` by another one of the same signal, by `stop` or with the signal.
`pause` and `resume` hold it, `stop` leaves the signal where it is and `finish` takes it to the end.

**It is one function** (version 1.1). `animate` took only seconds before, and `animate_by` the rest.
Who thinks in milliseconds writes `animate(shown, 1.0, 300)`, and the compiler proposed `300.0`,
which is five minutes. What `animate` takes has a trait of its own now, whose message says that 300
milliseconds are `0.3`. A `Duration` is taken too.

**One that lasts over five seconds is played in pieces.** A track has 600 steps at most, and an
animation with more was left to the frames of the app. Now it has the first of them, and the next
ones 200 ms before those are over, as a loop has.

**What is asked on the way is told as it shows.** `Node::frame` and the signal itself give the
place of that moment, and the track goes on.

**To begin costs what is in the element.** The first time that one moves it gets a pane of its own,
and what it paints is carried there. Nothing around it is laid out, placed or written again
(ADR-0010), and the pane stays for the next time. A test counts it.

## Alternatives Considered

- **Blocks in the API**: `animate(|| node.set_scale(0.95))`, as in UIKit, with the host going from
  the values before to those after. It is short for one step from a look to another, but a part that
  follows a finger, or two that depend on one progress, need something else. A layer makes blocks of
  a signal for the progress and closures that go from one value to another.
- **A handle that ends the animation when it is dropped**, as `Task` does. An animation is mostly
  begun and forgotten, and each use would have to say so.
- **One effect for all that moves a node.** A part that is set again would need all the others to be
  given again.
- **A track for colors.** They are read in each frame, beside the tracks (ADR-0034): a layer has a
  place and an opacity, but its quads have the colors.
- **To bake again only what changed.** All that moves is baked again when an animation begins, in 7
  µs for each loop that goes on. It is less than 1% of a frame for ten of them.

## Consequences

A row of three elements among others, that shrinks when it is pressed (MacBook M4, `--release`, no
window, medians of 60):

| | Instructions | Time |
| --- | ---: | ---: |
| The first time | 45,000 | 2.5 µs |
| Each time after that | 24,000 | 1.4 µs |
| A frame of it by hand | 21,000 | 1.1 µs |

It is the same among 100 rows and 4,000. A press of 80 ms has ten frames at 120 Hz, and now one.

- To set a part to a value costs as before: 874 instructions for the six of them once, where it took
  877. Only a node that follows something looks for what ends.
- A node that moved once keeps its pane and its layers, 0.6 KB, until it is removed. It is painted
  over what comes after it, as said in ADR-0088.
- A part that follows a signal that a text or a layout reads too stays on frames, as in ADR-0034.
- Random stories of nodes (ADR-0088) animate what they change every third turn, and compare the end
  with the same tree described at once. In 27,000 of them one bug showed: to ask for a place brought
  back an animation that had ended.

## Prior Art

- [`UIViewPropertyAnimator`](https://developer.apple.com/documentation/uikit/uiviewpropertyanimator):
  an animation that can be paused, stopped and finished.

## References

- [ADR-0010](adr-0010-placing-only-what-layout-changed.md), [ADR-0021](adr-0021-spring-motion.md),
  [ADR-0034](adr-0034-animations-baked-into-the-scene.md),
  [ADR-0088](adr-0088-elements-changed-by-hand.md),
  [ADR-0105](adr-0105-screens-that-change-in-other-ways.md)
- `crates/aratu-ui/src/animation/`, `crates/aratu-ui/src/host/moving.rs`,
  `crates/aratu-ui/src/host/edits/following.rs`
