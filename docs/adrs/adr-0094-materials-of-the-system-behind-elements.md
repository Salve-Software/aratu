# ADR-0094: Materials of the system behind elements

**Status:** Accepted
**Date:** 2026-12-25
**Version:** 1.1

---

## Context

The bars, menus, sheets and round buttons of Apple's systems are made of what is under them: a blur
until iOS 18, and glass that bends the light since iOS 26. A bar in a color of its own is the first
thing that tells an app apart from the ones of the system. The glass has no public description. It
follows what is under it, the appearance, the accessibility settings and the version of the system.

Android has no material for the views of an app. Its bars are plain colors, and the blur of its own
windows is not in its public interfaces.

## Decision

**`Element::material(Material)` shows a material of the system behind what is in an element**, as
large and as round as the element. `Material::GLASS` is what new bars and round buttons are made of,
and a blur before iOS 26 and macOS 26. `CLEAR_GLASS`, `BAR`, `ULTRA_THIN`, `THIN`, `REGULAR` and
`THICK` are the others that the systems name. `.tint(color)` colors it. It takes a value, a signal
or a closure.

**It is a view of the system, between the layers**, as a native view is (ADR-0066):
`UIVisualEffectView`, `NSGlassEffectView` or `NSVisualEffectView`. The compositor makes it from the
layers under it, so what scrolls there moves without the app. It differs from a native view in four
ways:

- It takes no touches, and no screen reader is told of it. They are for the element.
  `Material::GLASS.interactive()` is the one that a finger is on: the glass of iOS 26 lights up and grows
  only under a touch that is its own. It passes each of them on to the app, as a view that does nothing with
  a touch does, so the element hears what it heard before. Glass that moves is left out, as a native view is.
  UIKit gives a touch to the view that it began on until it ends. If that glass leaves the window under a finger,
  nothing is around it to pass the end on to, so the app is told that the touch was cancelled.
- It rounds its own corners. A layer that cuts would cut the light along the edge of the glass and
  its shadow too.
- A change of the tint, or from a blur to another, changes the view that is there. Only from a blur
  to glass does macOS need another one.
- What is in the element is painted over it. An element that gets a material later has its content
  taken to a layer above, and a box that its content gets later goes to the lowest layer over the
  material (`layer_right_over`).

**Glass that is close together is put in a group**: `Material::GLASS.group(group)`, with a
`GlassGroup::new(spacing)` that the elements share. Apple asks for it, as glass cannot show other glass, and
the glass of a group is drawn at once. Closer than the spacing, two pieces join, and one that moves away
comes off. The views of a group are in one `UIGlassContainerEffect` or `NSGlassEffectContainerView`, as
large as the window, so each stays where it was. The system leaves out the `zPosition` of such a view, so a
plain one is around it, and that is where the lowest glass of the group is. What is painted between two
pieces of a group is over both, which shows only if they overlap it.

**It takes the place of the `background`**, which is what shows where the system has no material, as
on Android and Linux. So a bar is described once:
`row().background(theme::surface).material(Material::GLASS)`.

## Alternatives Considered

- **A blur of our own, in the renderer.** It is the only way on Android, and it would look like none
  of the systems on Apple's. It needs what is under the element as a texture, which the processor's
  raster and the surfaces of Android do not have, and it wakes the app for each frame that scrolls
  under it.
- **To leave it to `native(...)`.** An app can make the view by itself, but not put its own elements
  over it with its round corners, or let the touches through.
- **A color of ours where the system has no material.** The app knows the color of its bars, and
  this crate does not.
- **An element that groups the glass in it**, as `GlassEffectContainer` does. A bar and what floats over a list
  are seldom in one element that has nothing else in it, and a value needs no node.
- **One group for all the glass of a window.** Glass that is far apart in the tree would join when it passes.
- **To tell the app whether there are materials**, and let it choose. Every bar would have two
  descriptions.

## Consequences

- On the simulator of an iPhone with iOS 27 and on macOS 26.6 the materials are those of the system,
  also when they fade, grow, turn, are cut by a scroll view or are in one another.
- On a MacBook M4 a blur takes 45 to 75 µs to make and glass 80 to 220. Another tint takes 1.3 and
  8.6 µs.
- A material has a layer of the scene, and what is over it another, with three views around it. A
  window with one is shown with Core Animation and not Metal, as one with native views.
- The compositor blurs again when something under it changes, as it does for the bars of any app.
- The border of an element is painted under its material.
- What is in an element stays as large as it is while its interactive glass grows, as it is in another layer.
  On iOS 27.2 a round button of 44 points gets about 60 wide. `UIView` would let the words grow with it.
- `NSGlassEffectView` has nothing for a pointer, so on macOS interactive glass is as the other.
- The words over glass do not follow its brightness by themselves, as those of a `UILabel` in it do.
- `NSGlassEffectView` has one radius for all corners.

In 20,000 random stories of nodes, one in eight of them with a material, what is changed by hand is
painted in the order of what is described at once.

## References

- [ADR-0066](adr-0066-native-views-between-the-layers.md),
  [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md)
- `crates/aratu-metal/src/materials.rs`, `crates/aratu-scene/src/material.rs`,
  `crates/aratu-ui/src/host/native_views.rs`, `examples/gallery`
- `crates/aratu-metal/tests/materials.m`, run from inside of the gallery
- Apple: `UIGlassEffect`, `UIVisualEffectView`, `NSGlassEffectView`
