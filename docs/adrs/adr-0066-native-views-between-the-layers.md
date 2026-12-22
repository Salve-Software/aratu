# ADR-0066: Native views between the layers

**Status:** Accepted
**Date:** 2026-12-22
**Version:** 1.0

---

## Context

A map, a video, a camera preview or a web page exists only as a view of the platform. Aratu draws
its own elements, so such a view has to be placed among them: it scrolls with a list, is covered by
a sheet and is cut by round corners.

On Android a window is one surface, which Aratu draws with Vulkan from a thread of its own (ADR-0033,
ADR-0037). A `View` of the activity can only be above or below all of it.

## Decision

**`native(view)` is an element.** It has a box in the layout, like an image, and the scene has a
layer for it (`Layer::native_view`), between the layers under and over it.

**On Apple systems the view goes between the layers.** `aratu-metal` puts the `UIView` or `NSView` in
the layer tree at the place of its scene layer. What is over it is drawn in a surface above it.

**On Android the view is under the window, which has a hole.** Each view is in a hierarchy of its own
(`SurfaceControlViewHost`), whose surface is under the surface of the window. The renderer clears
the pixels of its box (`set_hole`), with the round corners, and draws what is over it on top. A
`SurfaceControl.Transaction` moves the view together with the frame that has the hole in the new
place, so the two never part.

**The view receives its touches from the system** where nothing covers it: from Android 13 on, that
area is cut from the touchable region of the window. Before that, and with TalkBack on, the app
passes the touches on. Insets, the focus and the keyboard are forwarded to it.

**`aratu-web`** is a crate on top of this, with `WKWebView` and `WebView`.

## Alternatives Considered

- **Drawing the view into a texture** (`TextureView`, `PixelCopy`). It works for anything, but it
  costs a copy for each frame, video and protected content do not work, and it is a frame late.
- **Views over the window.** Nothing of the app could cover them, not even a menu.
- **A second window surface for what is over the views**, as Flutter does. Two surfaces of the size
  of the screen are drawn and composed all the time. The hole needs one.

## Consequences

The library of an app that has no native views grew from 2,797,936 to 2,844,656 bytes. In the inbox
(medians on the Android 17 emulator, before and after) a second of a fling takes 27.0 and 28.5 ms of
CPU, and the memory is 15.7 and 15.9 MB.

A drag that starts on a native view does not scroll what the view is in. A field of the app keeps
its focus when a field of the view takes the keyboard.

Android 11 to 13 use other paths in the code, and were not tested: the emulator here has Android 17.

## References

- [ADR-0033](adr-0033-an-android-shell-of-our-own.md),
  [ADR-0037](adr-0037-drawing-on-a-thread-apart-on-android.md),
  [ADR-0057](adr-0057-the-drawing-thread-is-told-by-messages.md)
- `crates/aratu-ui/src/host/native_views.rs`, `crates/aratu-metal/src/native_views.rs`,
  `crates/aratu-android/java/dev/aratu/NativeViews.java`, `crates/aratu-web/src/lib.rs`
