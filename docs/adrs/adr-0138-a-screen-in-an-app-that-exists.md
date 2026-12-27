# ADR-0138: A screen in an app that exists

**Status:** Accepted
**Date:** 2026-12-27
**Version:** 1.0

---

## Context

Nobody writes an app anew to try a framework. They try it on one screen of the app that they have, in
Swift, Kotlin or React Native. On Android any activity can have an app of Aratu since ADR-0117. On iOS an
app was all of the process: `aratu-metal` made the delegate of the application, the scene and the window,
and the view and the app were in thread locals, one of each.

An app that exists also has more than one such screen, often one over the other, and all of UIKit is on
the main thread. So several apps of Aratu have to share a thread, and each has to know its own window,
keyboard, tasks and timers.

## Decision

### A view controller, in a framework

`aratu build ios --framework` makes an `.xcframework` for phones and simulators, with one public class,
`AratuViewController`. It is written in Objective-C (`crates/aratu-metal/objc/`) and compiled with the
library: a class that Rust registers as the program runs has no symbol to link to, and so no name in
Swift. The controller makes the view, tells it whether it can be seen and what is around it, and closes
it as it is released.

It takes the place that a person expects. The bar of a `UINavigationController` hides while the screen is
on top, as a `page` has a bar. The way back of the first screen, by the button, by `go_back()` or by the
swipe from the edge, leads to the app around. Dark mode is that of the controller, and not of the window.

### Several apps take turns on one thread

What an app has in thread locals is put aside when another app gets its turn, and taken back at its next
one (`crates/aratu-ui/src/apps.rs`, `crates/aratu-metal/src/host/several.rs`). A turn begins with each call
of UIKit, for the app whose view it is about. An app stays in place until another one needs it, so one
that is alone on the screen is never moved. A call that comes in the middle of the turn of another app
waits for 5 ms and tries again.

A test reads the sources of `aratu-ui`: a thread local that is new has to say whether each app has its
own, or all share it.

### One graph of signals for all of them

Signals are shared, and so is what is built on them: a `persisted` value, a live query, a signal in a
`static`. What is written on one screen is on the other one.

- An effect runs in the turns of the app that made it, and until then it waits. That app is woken.
- Signals of the environment, as the size of the window, have a value for each app (`signal_per_app`). To
  write one tells only the readers of the app whose turn it is.
- A player hears the system in the turns of its own app, and the right to be heard is one for all
  (ADR-0134).

### A drag is for the screen, or for what is around it

A recognizer on the view, which the pans of the app around wait for, asks Aratu after 8 points whether the
drag would move something there: a list that can go on, a `stack` with a screen to go back to, an element
with `on_pan`. If not, it fails, and the swipe back or the sheet of UIKit takes the finger.

### JSON for what the two tell each other

`given::<T>()` reads the value that the app around gives, and `answer(value)` tells it something. Both are
texts, numbers, lists and maps, which Swift, Java and JavaScript have too. Serde makes a type of them.

### What is of the app around stays its own

Files, databases and passwords of the screen are in a folder and under a service of its own. The delegate of
the notifications is never taken, and no code of a hosted app ends the process.

### All of it is a feature

`hosted` turns it on, and only the command that makes the framework does. Without it `AppId` is an empty
type, and a turn is nothing.

## Alternatives Considered

### A graph of signals for each app

What Flutter does: each of its engines has an isolate, and two screens tell each other things through the
app around. It would be less code here. But a `thread_local!` with a signal in the code of an app would
belong to the one that asked first, and two stores for `persisted` would write one file.

### A thread for each app

UIKit is on the main thread, and an app that is not would wait for it at each touch, each layout and each
question of VoiceOver.

### One app at a time, which hands over

What Android has on its main thread (ADR-0117). One that is covered ends, with its state saved, and two
beside each other are not possible.

### The controller in Swift

The library would need a Swift compiler of a version close to that of the app, and a module that stays
stable between them. Objective-C needs neither.

## Consequences

### Positive

- An app that is alone pays nothing. `examples/starter`, as it ships for an iPhone, has 787,532
  instructions and had 787,528: none of the four is in a frame. The library of `examples/mail` for Android
  has the same size to the byte.
- In the app in Swift of `examples/notes/ios`, on the simulator of an iPhone with iOS 27.1 (M4, with other
  work on it), the first screen takes the main thread 30 to 60 ms, and the next ones 10 to 28. Each takes
  1 MB. The first one took 120 to 260 ms before the code of the keyboard was left for later (ADR-0044).

### Negative

- An app has one framework of Aratu. Two would have classes of the same names, and Objective-C takes one
  of them.
- The app around gets larger by the library: 4.3 MB for `examples/notes`, with a database, built with
  `--profile ship`.
- On Android the main thread still has room for one app.
- A stack in the middle of a transition is one for each app: a shared element does not fly from a screen
  of Aratu to one of UIKit.
- `aratu run` shows the screen by itself. In the app around, a change of the code needs the framework built
  again.
- It was tried on the simulator, and not on a phone yet.

### Neutral

- A `thread_local!` in the code of an app is of all its screens.

## Prior Art

- [Add Flutter to an existing app](https://docs.flutter.dev/add-to-app) and
  [Multiple Flutter screens or views](https://docs.flutter.dev/add-to-app/multiple-flutters): a screen as a
  view controller or an activity, and a group of engines that share what costs memory. The first of the
  alternatives above.
- [Integration with existing apps](https://reactnative.dev/docs/integration-with-existing-apps) of React
  Native: a factory makes a view for any view controller.
- [`UIHostingController`](https://developer.apple.com/documentation/swiftui/uihostingcontroller), which has
  a SwiftUI view in UIKit and is presented or embedded as any other view controller.

## References

- [ADR-0117](adr-0117-an-app-inside-of-any-activity.md): An app inside of any activity of Android
- [ADR-0134](adr-0134-sound-and-film-from-the-player-of-the-system.md): Sound and film from the player of
  the system
- [ADR-0044](adr-0044-the-screen-and-the-keyboard-together.md): The screen and the keyboard go together
- `docs/EXISTING_APP.md`, `examples/notes/ios`, `crates/aratu-ui/tests/apps`,
  `crates/aratu-metal/tests/host`
