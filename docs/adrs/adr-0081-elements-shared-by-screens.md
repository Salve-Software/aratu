# ADR-0081: Elements shared by screens

**Status:** Accepted
**Date:** 2026-12-24
**Version:** 1.1

---

## Context

A photo in a grid opens a screen where the same photo is large. The line under a tab goes under
another tab. To the framework these are two elements with two parents: one leaves, the other comes,
each with the transition of the content it is in (ADR-0042). People see one thing jump.

Platforms and other frameworks make the two into one: `Hero` in Flutter, `matchedGeometryEffect` and
the zoom transition in SwiftUI, `sharedElement` in Compose. What makes it hard is what is around the
element. Its screen slides, fades and cuts what is in it, a list has scrolled, and a finger takes
the screen away and brings it back.

## Decision

**`shared_element(key, spring)` says which elements are one.** The key is read again when the
signals it reads change, as a row of a list shows another item. Of the elements with a key only the
one in front shows, by the order of the tree and not by when each was mounted: a screen changed step
by step looks the same as one mounted anew.

**An element goes from the place of the one behind it to its own.** Both places are asked of the
layout for each frame, with what has scrolled, and are not measured once: they hold while a list
moves under a transition.

**It goes as far as its screen has come.** A `transition` and a page of a `Stack` know how much of
them is there, from 0 to 1. That number is the way done. So the element follows the finger that
swipes the screen away, waits where it waits, and goes back with it. When it comes with no
transition, or stays while the other leaves, the spring of the element moves it.

**It is free of what brings it.** Between the two elements and the pane both are in, the transitions
are left out: the slide, the fade and the scale of a screen do not add to the way, which is a
straight line, and nothing cuts the element or fades it. Scroll offsets, opacities and scales that
are not of a transition count.

**It is an offset and a stretch**, those of ADR-0042, so the whole way is baked and the compositor
plays it (ADR-0034). The box and the picture stretch; what is written in the element is laid out
once.

**A picture is cut, not distorted, in a box that changes shape.** How much of the image shows is
worked out from the size drawn, in the shader and, on Core Animation, along the track. It holds for
`animate_layout` too. An image that is fitted whole goes from the rectangle it paints, not from the
box around it. If that box has a color of its own, the image is fitted anew to what shows of the box
in each frame, in a layer more. Until the image is decoded at its new size, it shows at one that
was.

## Alternatives Considered

- **Four springs, from the old rectangle to the new**, measured when the element is mounted. It was
  written first. With a screen that slides in, the element slid too; with one that fades, it
  vanished and came back; a swipe back did not move it at all.
- **An overlay over the whole app** for the element on its way, as in Flutter and Compose. It has to
  be put there and taken back, and covers bars that should cover it. Here the element is drawn where
  it is in the tree: its screen is over the other one already.
- **The last one mounted shows.** Under an open photo, a row of the grid that was mounted late took
  its place.
- **A snapshot** of both screens, as the platforms' own transitions make. It costs two textures as
  large as the screen, and the way cannot be turned back in the middle without a cut.
- **A layout for each frame**, in the size the element has on the way. Texts would break elsewhere
  in each, and the app would be awake for all of it.

## Consequences

`examples/gallery --auto` opens and closes a picture every 0.8 s, on a MacBook M4, `--release`. The
app draws two frames for each, of 0.9 ms in the median and 3.0 ms in the 99th percentile, and sleeps
through the rest of the way, which Core Animation plays.

The random screens (`crates/aratu-ui/src/tests/random.rs`) have a panel that shares an element with
the rows under it, and rows that come, go and change places meanwhile. 1,670 of them with 30 changes
each look at rest as one mounted anew. In the pixel tests, a stretched picture is one that was cut
to the new shape, on Core Animation, Metal and in the processor's path.

The corners do not change on the way: a thumbnail with round corners opens with those of the large
one. What is written in both is not faded from one to the other.

The place of an element that was unmounted is the last one it had. An element that came from there
does not go back to it with its transition: it leaves with its screen.

Each of the elements has a pane with a layer of its own, and the one in front two. In a list, that
is one layer for each cell in sight.

## Prior Art

- [Hero animations](https://docs.flutter.dev/ui/animations/hero-animations) in Flutter,
  [`matchedGeometryEffect`](<https://developer.apple.com/documentation/swiftui/view/matchedgeometryeffect(id:in:properties:anchor:issource:)>)
  in SwiftUI and
  [shared elements](https://developer.android.com/develop/ui/compose/animation/shared-elements) in
  Compose: two elements with one name are shown as one.

## References

- [ADR-0025](adr-0025-images-as-pictures-with-a-texture-each.md),
  [ADR-0034](adr-0034-animations-baked-into-the-scene.md),
  [ADR-0042](adr-0042-layout-animated-as-an-offset.md)
- `crates/aratu-ui/src/host/shared_elements.rs`, `crates/aratu-ui/src/host/flights.rs`,
  `crates/aratu-render/src/shaders/picture.wgsl`, `examples/gallery`
