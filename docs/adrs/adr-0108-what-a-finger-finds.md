# ADR-0108: What a Finger Finds

**Status:** Accepted
**Date:** 2026-12-25, amended 2026-12-26
**Version:** 1.1

---

## Context

A finger finds the box on top, and what is around it hears of the finger too. So a veil over a list,
as a gradient that fades its end, or a badge over a button, keeps every finger from what is under
it. An app had no way to say otherwise.

The systems have two answers, and they are not the same. On iOS a view is left out with
`isUserInteractionEnabled`, with all that is in it. On Android nobody has to say anything: a view
that hears of no touch does not take one, and it goes to the view behind it. A decoration over a
button is in many apps.

## Decision

**`.hit_test(HitTest)` says what a finger finds in an element and in all that is inside of it**, as a
value, a signal or a closure:

- `Boxes`, the default: the box on top, as in UIKit, CSS and Flutter.
- `Listeners`: only what hears of fingers, as in the views of Android. That is what has a handler of
  taps, presses, drags, pinches or touches, a link, a field, a native view and what scrolls.
- `Nothing`: neither the element nor what is in it, as `isUserInteractionEnabled` in UIKit and
  `pointer-events: none` in CSS.

**The nearest one that is asked for counts, but for `Nothing`**, which nothing inside of it takes back.

**The search goes on under a box that does not count.** The scene gives the boxes under a point from
the top one down, and the host says which one is found. Only then is it asked who is around it, so
what bubbles is as before. A native view is told in the same way what covers it.

**A finger that slides off an element lets go of it** (version 1.1). `on_press` hears `false` as the
finger leaves the box and `true` as it comes back, for a lift outside of it taps nothing. A button
was lit until the finger was up.

**The second of two quick taps is not for what the first one opened** (version 1.1). For 0.4 s, a tap
at the same place only goes to the element that took the one before. A double tap on "Delete"
answered the dialog that had come up under the finger, and one on a row pressed what the next screen
has there. A tap at another place counts at once, so nobody has to wait for a dialog.

**What nobody says costs one check.** An app without `.hit_test` finds the box on top as before. With
it, a touch goes up the tree once for each box that it goes through, and a frame does nothing.

## Alternatives Considered

- **Layers that take no touch**, which the scene has for content that leaves. Each element would have
  a layer of its own for it, which the compositor then has to move.
- **A flag for each element that is left alone.** For `Listeners` that is most elements of an app,
  each one told again when it begins to hear of something. One word on what is around them says the
  same.
- **`box-none` of React Native**, for an element that takes no touch while what is in it does. An
  element that paints nothing is not found already, and `Listeners` does the rest.
- **To do as Android everywhere on Android.** The same app would answer to other touches on each
  system.

## Consequences

- A template may have elements with a `.hit_test` that reads no signal, and its copies have it too.
- With `Listeners`, a card that only covers a list does not keep fingers from the list. An app that
  wants that gives the card a `.hit_test(HitTest::Boxes)`.
- What a screen reader finds does not change: it reads what is there and acts on it by itself.

## Prior Art

- [`UIView.isUserInteractionEnabled`](https://developer.apple.com/documentation/uikit/uiview/isuserinteractionenabled),
  and [`pointer-events`](https://developer.mozilla.org/docs/Web/CSS/pointer-events) in CSS.

## References

- [ADR-0066](adr-0066-native-views-between-the-layers.md), [ADR-0091](adr-0091-fingers-heard-by-who-does-not-have-them.md)
- `crates/aratu-ui/src/host/gestures/touched.rs`, `crates/aratu-scene/src/hit_area.rs`
