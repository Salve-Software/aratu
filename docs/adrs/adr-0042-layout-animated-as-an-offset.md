# ADR-0042: Layout animated as an offset

**Status:** Accepted
**Date:** 2026-12-22, amended 2026-12-24
**Version:** 1.3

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

**A size is a stretch.** `animate_layout` has two signals more, how much wider and taller the
element is than layout made it, which the same spring takes to zero from the size it had. The first
time, what the element paints itself, its box, shadow, borders or image, goes to a layer of its own
under the rest of it. The placement of a layer has a stretch, so much wider and taller are its boxes
drawn. What is in the element is laid out once, where it will be, and cut where the box ends on the
way, along the sides that stretch. A text with no box is as large as it is at once. The way of a
stretch is baked as any other: Core Animation gets the bounds, the radius and the path of the shadow
of each box; the shaders add it to the size of a box, eight bytes more in what they take for a
layer.

**A page goes along with its end.** A scroll element whose content ends sooner than it had scrolled
to is at the new end at once, and shows as far as before by a lag that goes to zero on the spring of
what moved in it. What is under a box that closes stands still, and what is above comes down.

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
disposed of when it is gone. `Transition::still()` leaves it as it is, for a box that closes over
it. If it is wanted again before, new content comes while the old one leaves.

**A row that leaves closes** (version 1.3). `Transition::height_fraction` is the part of its height
that content has when it is away. It is the stretch above, driven by the signal of the transition,
so the content is laid out once and cut at the lower edge of its box. The rows below come up by
`animate_layout`. With the same spring their upper edge is that lower edge in every frame, because
all that a change moves sets off after the layout, at the same moment.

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
- **A size by a layout for each frame**, as in Compose. Texts break elsewhere on the way, and the
  app is awake for all of it.
- **A size by a scale** of the element from what it was, as FLIP does on the web. Its corners, its
  borders and what is written in it are distorted.
- **The box's rectangle written anew for each frame.** Nothing new in the backends, and the app
  awake again.
- **A row that fades while the ones below move over it**, as version 1.2 had it. Their texts are
  read one through the other for some 150 ms, and in a row with a pile of layers, as one with swipe
  actions has, each layer fades by itself and shows the one under it.
- **A box and its content always in two layers.** Sixty cards that only change places would have
  120.

## Consequences

`examples/cards`, sixty cards that are shuffled, taken, added and sorted, one of these every 0.8 s,
against the platforms' own ([conditions and ranges](../benchmarks/2026-12-21-phones-cards.md)): on
the iOS simulator 8.0 ms of CPU a second, 15.0 for `UICollectionView` and 105.7 for SwiftUI; on the
Android emulator 1.6 ms a frame, and 11.6 for `TransitionManager` over `TextView`s.

In the same example on macOS, the process went from 9.9 to 7.8 ms a second. Baking the motion of
sixty elements takes 300 µs with the caches warm, from 485: a signal's value is set in place, and
springs that set off together share their answer at each step, as a spring is linear in what it sets
off from.

Opening one of the seven questions of `examples/questions` and closing another, with a shadow each,
takes the app's thread 1.2 to 1.3 ms on the Android 17 emulator, for all of the way (`--auto`, one
every 0.8 s, two runs of 8 s, `--release`). The drawing thread has the rest.

The random screens (`random_tests.rs`) move, resize, bring and take away their items, and are
changed again on the way; at rest they are the same as a screen mounted anew. 1,700 of them with 40
rounds each were. In the pixel tests a stretched layer is one with larger boxes: byte by byte on
Metal, Vulkan and wgpu, and within the slack of its other tests on Core Animation.

Every element with `animate_layout` or `transition` has a pane of its own, with its layers, like one
with an offset. Past 64 that move at once they are told frame by frame (ADR-0034).

What is in the middle or at the end of a box that changes size is in its last place from the start:
it needs `animate_layout` too to go along. A gradient aslant has the ends of the last size on the
way. Once a box was stretched, its element keeps the second layer and a clip.

The rows of a list do all of this once it has keys (ADR-0064). An element that goes from one parent
to another is in ADR-0081, and an image is cut anew as its box changes shape.

## Prior Art

- [FLIP Your Animations](https://aerotwist.com/blog/flip-your-animations/), by Paul Lewis: lay out
  once, put the element back where it was by a transform, and let that go to nothing.

## References

- [ADR-0021](adr-0021-spring-motion.md),
  [ADR-0028](adr-0028-scale-and-rotation-as-a-layer-transform.md),
  [ADR-0034](adr-0034-animations-baked-into-the-scene.md)
- `crates/aratu-ui/src/host/layout_animation.rs`, `crates/aratu-ui/src/host/box_stretch.rs`,
  `crates/aratu-ui/src/host/end_lag.rs`, `crates/aratu-ui/src/host/exits.rs`,
  `crates/aratu-ui/src/transition.rs`, `examples/cards`, `examples/questions`
