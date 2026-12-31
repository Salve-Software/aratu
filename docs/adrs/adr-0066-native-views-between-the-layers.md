# ADR-0066: Native views between the layers

**Status:** Accepted
**Date:** 2026-12-22
**Version:** 1.6 (2026-12-26: menus, the back key, the wheel and the first size of views on Android;
2026-12-31: the keyboard on Android 11 and 12, and a field that is low on the screen)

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

**A drag is for the view if the view can follow it, and for the app if not.** The view under the
finger decides once, when the finger has moved some points:

- A scroll view that has room that way keeps the drag, and so does a view with a pan of its own, such
  as a map. Otherwise the app gets the touch from its start, with the time of each event, if
  something around the view moves that way (`can_drag_around`).
- On Android the root of each embedded hierarchy intercepts, as every `ViewGroup` that scrolls does.
  The app tells it ahead which of the four directions it takes, because it is on another thread. A
  view keeps a drag for itself with `requestDisallowInterceptTouchEvent`.
- On iOS a gesture recognizer on the view of the app decides at 8 points, before the ones of UIKit,
  which begin at 10. A `UIControl` may refuse with `gestureRecognizerShouldBegin:`.
- A touch that the view does not want, as on a label, is for the element around it.
- `contain_drags` on an element keeps what starts in it from moving what is around it.
- The wheel of a mouse over a view on Android goes by the same rule, for each turn.

**The keyboard has one owner.** A field of the app is left (`Input::FocusLost`) when a native view
takes the keyboard: on iOS when the hidden field of the app is not the first responder anymore, on
Android when the view that stands for it loses the focus. An alert only borrows the keyboard. On
Android a native view gets the focus if it takes it in touch mode, and only at the end of a tap.
While a field of the app is edited, touches are passed on by the app: the system would give the
focus to any window that is touched. The keyboard obeys only the window that asked for it, so the
back key hides that of a native view through the view.

**A field of a view comes over the keyboard as one of the app does** (version 1.5). One that was low on the
screen was written in behind the keyboard, for the page did not know that anybody writes. Now the shell tells
the app the number of the view, and where in it the field is, right before the keyboard comes
(`Input::NativeField`). On iOS that is the first responder in the view, and on Android the view that has the
focus. Of a page of the web it is all of the view, as nobody else knows its fields. A view that is taller than
the room over the keyboard shows its start, and the page in it goes to its own field.

**The system moves the keyboard of a view on Android, and tells nobody where it is.** The window of the activity
hears at once how much is covered in the end, and the content jumped there while the keyboard was still on its
way. The source of Android has the times of this slide: 275 ms to come and 340 to go, with one curve. So the
content is moved by those (version 1.5). It is a guess of when the slide begins, by a frame or two, and a phone
whose maker chose other times shows it. The keyboard of the app's own fields is moved by the app, and is not
guessed ([ADR-0044](adr-0044-the-screen-and-the-keyboard-together.md)).

**Before Android 13 a view of the activity stands in for the native one** (version 1.4 for Android 11, and
1.6 for 12). The keyboard comes only for the window of the activity there: a field of a web page had its
caret and no keyboard. On Android 12 the window of a view can have the focus of the system, but gets no
keyboard by that, and on Android 11 it never has it. So a view around the surface has the focus, and says
that it speaks for the one in it (`checkInputConnectionProxy`). It hands the field to the keyboard, and shows
and hides that when the view asks. The system does not say which call it is about, so that is told by the
stack, as for a popup. Keys go on to the view, and a tap does not wait there for a focus that never comes,
which took 0.4 seconds each time. `KeyboardOfView` has all of it, and is not there from Android 13 on.

**A native view on Android gets no focus by itself** (version 1.6). A phone on which a key was used is not in
touch mode, and there a window that comes gives the focus to its first view that takes one. A page of the web
went to its last link by that, as it was loaded. Now the window of a view does so only once it has the focus of
the system, which the keys of a user bring there. On Android 11 it is never in touch mode, and never has it.

**The back key of Android gets to the app also while a native view has the focus.** The system
passes it on from the window of the view since Android 15, and before that `BackOfView` does.

**A view on Android is mounted once its size is known**, which comes with the first frame that has
it. A web page keeps the zoom that fits its first size: in one that was mounted with 1 by 1 pixels,
and got its size a frame later, all was 3.8 times as large.

**A view on Android gets the color under it**, from the boxes of the elements that it is in, because
through the hole nothing of the app can show. A picture or a gradient there is not seen.

**A menu that a view opens on Android is in the window of the activity**: the options of a `Spinner`,
what an `AutoCompleteTextView` suggests, the handles of selected text. All are a `PopupWindow`, which
goes in the window of its view, and the surface of an embedded view ends where the view does. So the
activity answers `getSystemService` through `AratuDelegate`, and a popup gets a `WindowManager` of
ours. It adds the popup to the window of the activity, at the place of the view in it, and moves it
when the view moves. The popup finds the parameters that it wrote.

- A popup is told by the stack of the call: the first that is not a `getSystemService` is a method of
  `PopupWindow`. Others need the class of the system, to which `Window` casts for each dialog.
- The root of the view answers what is visible of the window as seen from the view, so that a popup
  finds the room above and below. `PopupWindow` reads the end of the window from the view itself for
  most menus, which is wrong here, and takes the larger of both rooms. So the room above is told to
  be at least that below.
- A popup grows out of its view. It compares both places on the screen in its first layout, in which
  the view does not know its own. For that moment the popup is where the view thinks that it is.

**`aratu-web`** is a crate on top of this, with `WKWebView` and `WebView`.

## Alternatives Considered

- **Drawing the view into a texture** (`TextureView`, `PixelCopy`). It works for anything, but it
  costs a copy for each frame, video and protected content do not work, and it is a frame late.
- **Views over the window.** Nothing of the app could cover them, not even a menu.
- **A second window surface for what is over the views**, as Flutter does. Two surfaces of the size
  of the screen are drawn and composed all the time. The hole needs one.
- **A `WindowManager` of ours for all that ask the activity.** `Dialog` and `SurfaceControlViewHost`
  cast it to a class that is not public, and would throw.
- **A context for native views, with that service.** Whoever makes a view would have to know of it,
  and a library that wants an activity gets another object. Popups would still have to be told apart.

## Consequences

The library of an app that has no native views grew from 2,797,936 to 2,844,656 bytes. In the inbox
(medians on the Android 17 emulator, before and after) a second of a fling takes 27.0 and 28.5 ms of
CPU, and the memory is 15.7 and 15.9 MB.

A web page that takes drags in its scripts, but does not scroll, loses them to the app without
`contain_drags`. On Android the keyboard shows other keys for some frames while the focus goes from
a field of the app to one of a web page.

An activity that is not `AratuActivity` has to pass `getSystemService` on, or its menus are cut. The
menu of a view that is scaled opens where it would without the scale. The tooltips of views and the
magnifier of selected text are not popups, and stay as the system leaves them in an embedded view.

Android 11 to 14 use other paths in the code. The tests ran on the emulators of 11 to 15 for the first time on
31 December 2026, and until then on 17 alone. On 13 none of them reaches the way of a touch or a wheel straight
to a view: a test counts as an assistive technology there, whatever it asks for.

## Prior Art

- [`SurfaceView`](https://developer.android.com/reference/android/view/SurfaceView) of Android: a
  surface behind the window, which gets a hole that shows it.
- [Platform views](https://docs.flutter.dev/platform-integration/android/platform-views) in Flutter:
  its ways to do the same. One of them is an alternative above.
- [`DisplayImeController`][ime] of Android's SystemUI: the times and the curve with which it slides the keyboard.

[ime]: https://android.googlesource.com/platform/frameworks/base/+/refs/heads/main/libs/WindowManager/Shell/src/com/android/wm/shell/common/DisplayImeController.java

## References

- [ADR-0033](adr-0033-an-android-shell-of-our-own.md),
  [ADR-0037](adr-0037-drawing-on-a-thread-apart-on-android.md),
  [ADR-0057](adr-0057-the-drawing-thread-is-told-by-messages.md)
- `crates/aratu-ui/src/host/native_views.rs`, `crates/aratu-metal/src/native_views.rs`,
  `crates/aratu-metal/src/uikit/drags.rs`, `crates/aratu-android/java/dev/aratu/NativeViews.java`,
  `crates/aratu-android/java/dev/aratu/NativeViewRoot.java`,
  `crates/aratu-android/java/dev/aratu/PopupWindows.java`, `crates/aratu-web/src/lib.rs`
- The tests: `crates/aratu-metal/tests/native_drags.m`, and `TouchTest.java`, `MenuTest.java` and
  `PageTest.java` in `crates/aratu-android/tests/apps`, on the examples `views` and `browser`
