# ADR-0145: Icons That Can Be Read Over the App

**Status:** Accepted
**Date:** 2026-12-28
**Version:** 1.0

---

## Context

The phone draws the clock and its signs over the app, light or dark. They followed the background of the app, so a
light phone had dark ones, also over a header in a strong color or a photo that goes up to the edge. There the clock
could hardly be read, and the app could do nothing about it.

Elsewhere an app says for each screen which ones it wants. That is forgotten for the one screen with a photo, stays
as it was after that screen has closed, and cannot be known for a photo that a user took, or for a page that
scrolls.

## Decision

### Aratu looks at what is under them

A scene knows its colors. `Scene::color_in` goes through the layers from the topmost one down, and mixes what it
finds in the middle of a region until nothing shines through: boxes, gradients, and photos by eight of their texels.
Layers count as they are placed, moved, faded and cut then. It is asked for the two sides of the status bar, where
the clock and the signs are, and not for the middle, which a camera has. On Android the bar with buttons at the
bottom is another region, as a page may be dark there and light at the top.

The icons are dark above half of the brightness, by the weights 0.299, 0.587 and 0.114 for red, green and blue. They
change back only 0.05 beyond that, so a color in the middle does not make them flicker.

An app has nothing to set. `Headless::status_bar_icons` tells a test what a user sees.

### Only when something changed, and seldom while things move

A look is taken after a call that changed the scene. While a finger scrolls this is ten times in a second, and what
is seen counts only if the look before saw the same. So a list whose rows are light and dark in turn leaves the
icons alone. When everything has come to rest there is a last look, which counts at once.

What moves along a track (ADR-0034) is seen where it ends. The icons change as a page comes in, and not
after it is there.

### What is not known is left to the phone

A map, a page of the web and a camera are drawn by the system, and their colors are not known. There the icons are
those of the appearance, as before. This is right for a blurred bar, which follows the appearance too.

## Alternatives Considered

- **A function for it**, such as `light_status_bar(when)`. It is what the others have. Each app has to think of it,
  and one that is written without a phone at hand does not see that it is missing.
- **A look at the frame that was drawn.** It has views of the system too. To read it back the app waits for the GPU,
  and has a copy of the pixels.
- **To have the system measure it**, as Android does for the handle of its gestures. An app cannot ask for that.
- **A veil under the icons**, a gradient from dark to clear. It lies over each photo, also over one that needs none.

## Consequences

### Positive

- `cargo test -p aratu-ui --release what_a_look_costs -- --ignored`, on a Mac M4: 3.7 µs for a look at a scene of 60
  layers with 1,200 boxes. It is there ten times in a second at most, and never while nothing changes.
- It adds 11,072 bytes to the library of an Android app, 4,036,576 before, and 32 bytes to the one of an iPhone app,
  3,787,808 before (arm64, profile `ship`).
- The tests look at the bar itself, on an emulated phone with Android 17 and on a simulated iPhone with iOS 27.0.

### Negative

- A color near the middle, such as an orange, gets dark icons where some apps have light ones. Dark ones can be read
  better there.
- Letters and icons of the app do not count. Under the clock there should be none.
- A photo that is dark at one side and light at the other has one kind of icons, by the mean of both. A phone has one
  color for all of them.

## Prior Art

- [`RegionSamplingHelper.java`](https://android.googlesource.com/platform/frameworks/base/+/refs/tags/android-14.0.0_r1/packages/SystemUI/shared/src/com/android/systemui/shared/navigationbar/RegionSamplingHelper.java)
  of Android, by which the handle for gestures is light or dark: the system measures the brightness of the screen
  under it. The border at 0.5 and the 0.05 against flicker are from there. Here it is the clock, and the scene is
  looked at instead of the pixels.
- Flutter has [a function](https://api.flutter.dev/flutter/services/SystemChrome/setSystemUIOverlayStyle.html) for
  it, to be called for each new page. Its bar for the top of a page does this by itself.
- [`preferredStatusBarStyle`](https://developer.apple.com/documentation/uikit/uiviewcontroller/preferredstatusbarstyle)
  of UIKit, which a controller answers for its screen. It is how the icons are set here on an iPhone.

## References

- ADR-0034: Animations baked into the scene
- ADR-0136: What every second app needs, which has the screens without bars
- `crates/aratu-scene/src/seen_color.rs`, `crates/aratu-ui/src/bars.rs`, `crates/aratu-metal/tests/bar_icons.m`,
  `crates/aratu-android/tests/apps/BarIconsTest.java`
