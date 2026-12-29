# ADR-0030: An activity of our own on Android

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.6

---

## Context

Android ran in the system's `NativeActivity` (ADR-0014), which gives native code a surface, a
queue of touches and keys, and one rectangle. It has no `InputConnection`: an input method can only
send it key events, so there is no autocorrection, no suggestion, no composition and no emoji from
the keyboard. winit asks for the keyboard on the window's root view, which is not a text editor.
The rectangle is measured below an action bar the app never shows, says nothing of the keyboard,
and from target 35 covers the whole window.

## Decision

`crates/aratu-android` holds `AratuActivity` and the bridge to it. It was a subclass of
`NativeActivity`, and since version 1.6 it is an `Activity` with an `AratuDelegate`, which has all
of what follows and runs in any other activity too (ADR-0117). The native library draws, with a loop
of the shell's own (ADR-0033).

**An invisible editor.** The activity adds a one-pixel view that is a text editor and owns an
`Editable`. The input method edits it through a `BaseInputConnection`, and once per batch of edits
the activity passes the whole state on: the text, the selection and the range being composed. The
shell delivers it as `Input::Edit`, and the focused field replaces what it holds. When the app
changes the field, or the user moves the caret by touch, the whole state goes the other way and
the input method restarts on it. The shell remembers what the Java side last held, so a change is
never echoed. Flutter and GameActivity exchange whole states for the same reason: two editors that
apply each other's operations drift apart.

**The edges of the window.** The activity reports the insets of the system bars, the cutout and
the keyboard, whichever covers more on each side. They are the safe area, so what follows
`safe_area()` rises above the keyboard. How the two go together as it slides, which the activity
does by moving the keyboard itself, is in ADR-0044. While the bars slide, a
`WindowInsetsAnimation.Callback` reports the edges of every frame of their animation. The window
lays out under the bars on every target.

**The bar icons** are dark over a light `Config::background` and light over a dark one.

**The bridge.** Natives are registered from Rust as the activity is made. What Java hears waits in an
inbox of the activity, consecutive edges or edits replace each other, and a bell wakes the loop.

**Going back** (version 1.2). While the app has somewhere to go back to, the activity registers an
`OnBackInvokedCallback`; when it does not, the system handles the gesture and shows where it leads.
While there is a keyboard another one, ahead of the input method's, takes that away (ADR-0044).

**No renderer for views** (version 1.4). The activity is not hardware accelerated: its views draw
nothing, as its window is a Vulkan surface, and Android loads the renderer of views, with an OpenGL
context, for activities that are. The menu over text and the loupe are windows of the system's, each
with a renderer of its own while it shows. The inbox of `examples/mail` takes 20.2 MB of PSS on the
emulator where it took 24.9, against 15.4 for Views.

**No Gradle still.** `examples/android.sh` compiles the class with `javac` and `d8` from the SDK
and adds a 10 KB `classes.dex` to the APK.

`aratu-android` joins `aratu-metal` as a crate with `unsafe`, for JNI.

## Alternatives Considered

- **`GameActivity`.** Its input connection exchanges whole states as this one does, and it reports
  insets, but it comes as an AAR with a C++ library and asks for Gradle; this is one class.
- **Text from key events alone.** What `NativeActivity` gives: enough for a hardware keyboard,
  not for a phone.
- **Passing each edit as an operation.** Less data, but both sides must apply the same rules to
  selections, surrogate pairs and batches, and an app that rewrites the text while the user types
  breaks the order. A field's text is short.

## Consequences

Checked on the Android 17 emulator with Gboard: the keyboard shows and hides with the focus, the
form rises above it, words start in capitals, suggestions appear, letters, backspace, accents and
emoji arrive, and the action key submits; after the app clears the field, the keyboard starts over
on the empty text. Gboard committed each key in this field without a composition; the range being
composed, and the line drawn under it, are covered by tests.

This activity is also where TalkBack finds the scene's elements (ADR-0027).

Since version 1.5 the examples target API 36, as the stores ask of new apps; the activity already
drew under the bars and took its insets itself. On the Android 17 emulator the form and Gboard rose
in the same frames, with no frame unlike both of its neighbours in a film of it showing and going,
a message of `mail` went back to the inbox with the system's back, and the reader's suite passed
three times out of four: once, a change to the window came in the two seconds it listens to a
blinking caret, half a second after a paste. The native arm of the benchmarks still targets 34.

## Prior Art

- [GameTextInput](https://developer.android.com/games/agdk/add-support-for-text-input), and
  [`TextInputClient`](https://api.flutter.dev/flutter/services/TextInputClient-mixin.html) of
  Flutter: the text, the selection and what is composed cross the bridge as one state.

## References

- [ADR-0014](adr-0014-android-through-the-portable-path.md)
- [ADR-0026](adr-0026-text-input.md),
  [ADR-0044](adr-0044-the-screen-and-the-keyboard-together.md),
  [ADR-0117](adr-0117-an-app-inside-of-any-activity.md)
- `crates/aratu-android/`
