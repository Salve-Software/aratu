# ADR-0042: Layout animated as an offset

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.0

---

## Context

Layout puts elements in new places at once, and `show` and `each` mount and unmount at once. A list
that takes a row away, a grid that is sorted, a banner that opens: native toolkits animate all of
it, and an app that jumps looks broken next to one that does not. An app could not do it by itself,
as it does not know where layout puts things.

Animations that only move are already baked into the scene, and the compositor plays them while the
app sleeps (ADR-0034). Animating layout must not lose that.

## Decision

**A move is an offset.** `animate_layout(model)` gives an element two signals, how far across and
down it is from its place. When layout gives it another place, the host puts them aside by as much
as it moved, so it is drawn where it was, and a spring takes them to zero. Layout runs once. What
moves is the offset of the element's pane, like that of `.offset`, which it adds to: it is baked,
played by the compositor, touched where it is drawn and read where it is. An element sent elsewhere
on its way goes on from where it is at the speed it has.

**Within what it is in.** An element springs when its place in its parent changes, not when the
parent moves: it goes along with that, at once or on a spring if the parent has one.

**Not where it would be wrong or wasted.** Nothing springs the first time it is laid out, when the
view changes size, in a row of a list that shows another index, or when neither end of the way is in
sight.

**Content comes and leaves.** `transition(...)` says how the content of a `show`, or a child of an
`each`, looks when it is away: faded, scaled, moved. One signal goes from one, away, to zero, in
place. What is there when its parent is first shown does not come; what is mounted later does.
Content that leaves is out of the layout at once, so what is around it can move; it is drawn where
it was in its container, is no longer touched, scrolled, written in or read, and its scope is
disposed of when it is gone. If it is wanted again before, new content comes while the old one
leaves.

**One waking.** The app wakes when all the courses told to the scene are over, or 250 ms after one
whose end something waits for. It used to wake for the first, and tell the scene of the rest again.

## Alternatives Considered

- **Animating the layout itself**: a layout for each frame, on the main thread, for what an offset
  does with one.
- **An implicit context**, SwiftUI's `withAnimation`: every change made inside it is animated. It
  needs the difference between two whole views. Here a change reaches the properties that read it,
  and what is animated is said where the element is. It can be put on top later.
- **Places in the window** instead of in the parent, the usual FLIP: when a card jumps, a title in
  it that animates would slide out of the card by itself.
- **Keeping the room of content until it is gone.** What is below would wait, then jump.
- **Bringing leaving content back** when it is wanted again. Whether a `show` keeps the state of its
  content would depend on how fast it is asked for.
- **Animating sizes.** It takes a layout a frame for the content, or a scale that distorts it. A
  size changes at once.

## Consequences

`examples/cards`, sixty cards that are shuffled, taken, added and sorted, one of these every 0.8 s,
against the platforms' own ([conditions and ranges](../benchmarks/2026-12-21-phones-cards.md)): on
the iOS simulator 8.0 ms of CPU a second, 15.0 for `UICollectionView` and 105.7 for SwiftUI; on the
Android emulator 1.6 ms a frame, and 11.6 for `TransitionManager` over `TextView`s.

In the same example on macOS, the process went from 9.9 to 7.8 ms a second. Baking the motion of
sixty elements takes 300 µs with the caches warm, from 485: a signal's value is set in place, and
springs that set off together share their answer at each step, as a spring is linear in what it sets
off from.

The random screens (`random_tests.rs`) move, bring and take away their items, and are changed again
on the way; at rest they are the same as a screen mounted anew. 2,000 of them with 40 rounds each
were.

Every element with `animate_layout` or `transition` has a pane of its own, with its layers, like one
with an offset. Past 64 that move at once they are told frame by frame (ADR-0034).

Not there: sizes, the rows of a list whose neighbors grow or go, and an element that goes from one
parent to another.

## References

- [ADR-0021](adr-0021-spring-motion.md),
  [ADR-0028](adr-0028-scale-and-rotation-as-a-layer-transform.md),
  [ADR-0034](adr-0034-animations-baked-into-the-scene.md)
- `crates/aratu-ui/src/host/shift.rs`, `crates/aratu-ui/src/host/passage.rs`,
  `crates/aratu-ui/src/transition.rs`, `examples/cards`
