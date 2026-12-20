# ADR-0011: A UIKit Host of Our Own on iOS

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.0

---

## Context

**Current Situation:**
ADR-0004 took winit for the window, the input and the event loop on every platform. On Apple
platforms Aratu has since replaced the rest of what winit drove: frames are paced by `FrameClock`
(a display link) and presented by the backends in `aratu-metal` (ADR-0005, ADR-0009).

**Problem:**
winit 0.30.13 does not adopt the `UIScene` life cycle, and with the iOS 27 SDK an app built on it
does not open. ADR-0004 also recorded that winit decides when input is delivered.

**Requirements:**

- The examples open on iOS 27, on every Apple backend
- Touches reach the app in the callback UIKit delivers them in
- The frame loop, the report and the app contract stay the ones the desktop shell uses

---

## Decision

**On iOS the shell does not use winit.** `aratu-metal::uikit` registers three Objective-C classes
with objc2's `define_class!`:

- an app delegate, which answers scene connection with a `UISceneConfiguration`
- a scene delegate, which creates the `UIWindow` and its root view controller
- one `UIView` subclass that fills the window and reports to a `Host` trait: the first layout
  (`attached`), later geometry changes (`resized`) and touches

`aratu-shell::ios` implements `Host` and drives the same `Session` the desktop shell drives
(`session.rs`): `attached` creates the renderer and the `FrameClock`, the clock's tick draws a
frame, a touch becomes pointer input. winit and `aratu-wgpu` are not dependencies on iOS.

**What the view reports** is its size in pixels, the display scale and the safe-area margins, and
only when one of them changed:

- The scale comes from `traitCollection.displayScale`. `contentScaleFactor` of a view that does
  not draw itself is 1 on a 3x screen, which rasterized the glyphs at a third of their size.
- The safe area reaches the app as `View::safe_area`. `aratu-ui` exposes it as `safe_area()`, a
  reactive read, and `padding_edges` pads each side by its own amount. Nothing is inset
  automatically: a screen decides which element stays clear of the status bar and which
  background runs under it.

**What a bundle must declare** in `Info.plist`: `UIApplicationSceneManifest`, without which UIKit
does not connect a scene, and `CADisableMinimumFrameDurationOnPhone` for 120 Hz on a phone.

**Verified** on the iOS 27.0 simulator (iPhone 18 Pro): `tiles` and `rects` run on the layers,
surface, Metal and adaptive backends at the simulator's 60 Hz, a tap reaches `on_tap`, and the
content stays inside the safe area. The simulator is not a device: no number from it is recorded
as a result.

---

## Alternatives Considered

1. **Wait for `UIScene` support in winit**: leaves iOS closed for as long as that takes.
2. **Fork winit's iOS backend**: a fork to maintain for what is one view and four touch callbacks
   here, and input would still arrive when winit's loop delivers it.
3. **Typed bindings (`objc2-ui-kit`) in place of `msg_send!`**: not adopted yet, the host makes
   about twenty UIKit calls. To be revisited when it grows (text input, gestures).
4. **Inset the root by the safe area by default**: correct with no code for a plain screen, but a
   bar or a list that runs under the system UI would then need an opt-out on every screen. The
   explicit value covers both.

---

## Consequences

### Positive

- The examples open and take touches on iOS 27, on the four Apple backends
- Input arrives in UIKit's own callbacks; coalesced and predicted touches are within reach
- One `Session` for desktop and iOS: the frame loop is not written twice

### Negative

- **The host is ours to write.** Missing today: more than one touch at a time, keyboard and text
  input, rotation (the bundles are portrait only), life-cycle events for the app, accessibility.
  - **Mitigation:** Phase 8 of the roadmap; each one lands with a scenario that needs it.
- **`run` does not return on iOS**, because `UIApplicationMain` does not. At `max_frames` the
  shell prints the report as one line of JSON and exits.
- **Class conformance is checked by UIKit at run time**: a scene delegate that does not declare
  `UISceneDelegate` aborts at scene connection, not at compile time.

### Neutral

- Desktop keeps winit (ADR-0004 stands there).
- An app that reads no safe area draws under the status bar and the home indicator.

---

## References

- ADR-0004, ADR-0005, ADR-0009
- `crates/aratu-metal/src/uikit.rs`, `crates/aratu-shell/src/ios.rs`
- `examples/tiles/ios/`, `examples/rects/ios/`
