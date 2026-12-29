# ADR-0117: An app inside of any activity of Android

**Status:** Accepted
**Date:** 2026-12-26
**Version:** 1.1

---

## Context

An app ran in `AratuActivity`, a subclass of the system's `NativeActivity` (ADR-0030), under the
glue of the crate `android-activity` (ADR-0033). It left out three kinds of apps:

- **Those with a library that needs its own activity.** A class of Java has one superclass, and
  what AndroidX has for permissions, results and dialogs is in `ComponentActivity` and
  `FragmentActivity`. Of 33 published modules with Kotlin that were looked at, 23 need one.
- **Those that exist already**, where a screen made in Aratu had no way into their activity.
- **Those whose Java and Kotlin call the app and wait for the answer.** Such code runs on the main
  thread, where it makes views, handlers and players. The glue starts a thread for the app, so each
  call would go to another thread and back, and the two threads can wait for each other: at every
  change of the activity the glue stops the main one until the app has answered, with no limit.

Native code of such libraries also looks for classes of the app by name, at any time. JNI's
`FindClass` uses the class loader of the Java method beneath it, and finds nothing of the app under
a callback of the system.

## Decision

**A public object of Java, `AratuDelegate`, runs an app inside of any activity.** The activity makes
it a field and passes on the calls that only it gets: `onCreate`, `onNewIntent`, `onActivityResult`,
`onRequestPermissionsResult` and, for the menus of native views (ADR-0066), `getSystemService`. The
object hears of the rest by itself: the life of the activity from
`registerActivityLifecycleCallbacks`, the memory from `ComponentCallbacks2`, and the focus and the
configuration from the views that it adds. The manifest names the library of the app in a
`<meta-data>`. `AratuActivity` is now an `Activity` with such a field, for apps that need no other.

**The library has two symbols**, `open` and `run`. `open` registers the other native methods.
`aratu::main!` writes `run`, in place of the `android_main` of before, which nothing calls anymore.

**Touches, the wheel and keys come from a view** over the window. A touch crosses JNI once, with all
its fingers and the places since the last one. The view asks for touches as they come, and not once
per refresh (ADR-0084). Keys that no view has taken come from its listener for unhandled keys.

**The app lives on a looper, which gives it turns.** A turn takes the events that wait, runs what is
due, draws a frame if it is time for one, and returns the time of the next. Three things lead to a
turn: a bell that any thread rings (`eventfd`), an alarm (`timerfd`), and the tick of the
`Choreographer`. Each goes through `Native.turn()`, so a method of the app is beneath every one.

**The looper is that of a thread of the app, or of the main one when the app asks for it**, by
`<meta-data android:name="dev.aratu.main_thread" android:value="true" />` or
`setRunsOnMainThread(true)`. The code is the same but for this:

- What Java tells is handled before the call returns, when it is a touch, a key, a change of the
  window, the end of the activity, or the state to save. The rest waits for the bell.
- A call that comes in the middle of a turn waits for the next one: the app is never in two at once.
- What an app runs on the main thread runs in the call, and what it throws goes on to the Java
  beneath. A panic becomes a `RuntimeException` with its message, except in `ship`, which aborts.
- There is one app on the thread, as the host of the UI is in thread locals. When the activity of
  another app is made, the first one saves its state and ends, and `App::end` gives back what it
  had. It starts from that state when its activity is in front again. Since version 1.1 this is so for
  an app by itself, and in a library for another app several take turns (ADR-0138).

**The main thread waits for nobody without a limit.** The surface that goes needs only the thread
that draws to let go of it. The state to save is waited for one second. The answer to the system
that the window is drawn is a callback of the frame, sent when the frame's surfaces are applied.

**An inbox per activity** has the events, the window, the configuration and the saved state. Before
there was one for the process.

**The theme goes one way**: from the system to the app, which may choose another, and from there to
the activity, through `setOnAppearanceChanged`. The app reads the theme of the system from
`Resources.getSystem()`. That of the activity may be the one that the app chose.

**Dialogs are drawn by the GPU, and nothing is started for them before there is one.** The manifest
has `android:hardwareAccelerated="false"`, because with it on the system starts the renderer of its
views together with the activity, which has none to draw. A dialog takes the setting from the window
of the activity. So the object sets the flag on that window, which the system does not draw itself,
as the app owns its surface.

## Alternatives Considered

- **The queue of touches of the window, as `NativeActivity` has it.** Native code gets a touch from
  it before the views do, and would have to know what a library shows to leave the touch alone.
  `AInputQueue_fromJava` exists from Android 13 on, and Aratu runs on 11. The queue is no shorter
  either: the system fills it from the main thread too, through a pipe, and waits for an answer to
  each event.
- **A `Window.Callback` around that of the activity.** It sees touches before the views do, and
  libraries put callbacks of their own there, in an order that nobody controls.
- **`MessageQueue.addOnFileDescriptorEventListener`** for the bell and the alarm, with the Java
  method beneath for free. The tick of `AChoreographer` still came from native code.
- **A loop of our own with `ALooper_pollOnce`** on the thread of the app. It is what there was, but
  a handler of Java made on that thread never ran, and the main thread cannot have one.
- **Every app on the main thread**, as on iOS. The views of the system, the input method and
  TalkBack would wait for the app, and the app for them, in each app that has no use for it.
- **The app on its thread, and each call passed there and back.** Two changes of thread for a call,
  and a deadlock when both wait.
- **To keep `android-activity`** for the thread and the events. What is left of it is a queue behind
  a lock that the main thread waits on.

## Consequences

On the Android 17 emulator at 120 Hz, drawn by the GPU of a MacBook M4. A touch is on the screen as
soon as before, and as soon on either thread. Milliseconds from when the app has it, medians of three
rounds, in turns (ADR-0084 tells how):

| | `NativeActivity` and its queue | A view, before the loop changed | On a thread of its own | On the main thread |
| --- | ---: | ---: | ---: | ---: |
| Ink | 14.5, 16.2, 14.9 | 16.3, 14.9, 15.1 | 14.1, 14.8, 14.7 | 14.9, 14.4, 14.7 |
| A dragged list | 15.1, 15.2, 15.1 | 15.0, 15.1, 16.1 | 14.8, 16.0, 15.1 | 15.3, 14.9, 16.1 |

The first two columns were measured together, and so were the last two.

`examples/mail` starts as fast: `am start -W` had medians of 94 ms with `NativeActivity` and 96 with
the delegate (40 starts of each), and of 95 on either thread (32 of each). The library got 2.5%
smaller, as `android-activity` and its loop are gone: the APK of `examples/drawing` went from
5,472,888 bytes to 5,337,720. `examples/mail` takes the same memory 3 s after its start on either
thread, 16.3 and 16.2 MB (medians of 5), and the flag for dialogs adds nothing: 16.3 MB with it and
without. With `android:hardwareAccelerated="true"` it takes 20.7.

The tests of `aratu-android` drive the examples in `AratuActivity`, and six of them again in
`tests/host`, an activity of another app that has the app on the main thread, a button of its own
over it, and a theme of its own.

What it costs:

- Before Android 14 the times of touches are whole milliseconds: `MotionEvent` gives nanoseconds
  only from there on. The queue gave them on every version. The speed of a fling is measured over
  many touches, and a finger that is led ahead (ADR-0084) is up to 1 ms off.
- On the main thread, a handler of the app that takes long holds the views of the system, and the
  system reports an app that does not answer in 5 s. On its own thread only the app stops.
- On the main thread there is one app. Two activities that show at once, in a split screen, cannot
  both have one: the one that is behind keeps its last frame.
- Views that the activity adds are not drawn, because the window's surface belongs to the app. They
  get touches. Dialogs, menus and other windows are as in any activity.
- It was tried on the emulator of Android 17 alone, in `HostActivity` of the tests. The runtime of
  React on Aratu, in a repository of its own, runs in an `AppCompatActivity` since the same day.

## Prior Art

- [`FlutterActivityAndFragmentDelegate`](https://github.com/flutter/flutter/blob/master/engine/src/flutter/shell/platform/android/io/flutter/embedding/android/FlutterActivityAndFragmentDelegate.java)
  of Flutter: one object with all that an activity and a fragment do alike. There it is private, and
  here any activity may have it.

## References

- [ADR-0030](adr-0030-an-activity-of-our-own-on-android.md),
  [ADR-0033](adr-0033-an-android-shell-of-our-own.md),
  [ADR-0084](adr-0084-touches-as-they-come.md),
  [ADR-0047](adr-0047-the-apps-life-and-what-it-keeps.md)
- `crates/aratu-android/java/dev/aratu/AratuDelegate.java`, `crates/aratu-android/src/turns.rs`,
  `crates/aratu-android/src/inbox.rs`, `crates/aratu-shell/src/android.rs`
