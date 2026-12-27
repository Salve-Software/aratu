# ADR-0138: A screen in an app that exists

**Status:** Accepted
**Date:** 2026-12-27
**Version:** 1.1

---

## Context

Nobody writes an app anew to try a framework. They try it on one screen of the app that they have, in
Swift, Kotlin or React Native. On Android any activity can have an app of Aratu since ADR-0117, but its
build had to find the library, the classes and the resources in four folders. On iOS an app was all of
the process: `aratu-metal` made the delegate of the application, the scene and the window, and the view
and the app were in thread locals, one of each.

An app that exists also has more than one such screen, often one over the other. All of UIKit is on the
main thread. On Android each app had a thread of its own, and two of them wrote what is `persisted` over
each other, as each had read the file when it opened. So several apps of Aratu have to share a thread,
and each has to know its own window, keyboard, tasks and timers.

## Decision

### A view controller, in a framework

`aratu build ios --library` makes an `.xcframework` for phones and simulators, with one public class,
`AratuViewController`. It is written in Objective-C (`crates/aratu-metal/objc/`) and compiled with the
library: a class that Rust registers as the program runs has no symbol to link to, and so no name in
Swift. The controller makes the view, tells it whether it can be seen and what is around it, and closes
it as it is released.

It takes the place that a person expects. The bar of a `UINavigationController` hides while the screen is
on top, as a `page` has a bar. The way back of the first screen, by the button, by `go_back()` or by the
swipe from the edge, leads to the app around. Dark mode is that of the controller, and not of the window.

### An activity, in an `.aar`

`aratu build android --library` makes one file that Gradle takes with one line: the native library, the
classes, the resources, and a manifest with the permissions of the features in use. In it is also what the
build of the app around must not rename or leave out, as native code finds classes by their names, and
they their resources.

`AratuActivity` opens with a value and closes at the first answer, which is all that an activity can give
back. One that other apps may start takes no value, as what is chosen there is not for them. For anything
else an activity makes an `AratuDelegate`, as before.

### Several apps take turns on one thread

What an app has in thread locals is put aside when another app gets its turn, and taken back at its next
one (`crates/aratu-ui/src/apps.rs`). An app stays in place until another one needs it, so one that is
alone on the screen is never moved. The thread is the main one on iOS, and on Android the one that the
apps of the library have to themselves, or the main one if they ask for it.

On iOS a turn begins with each call of UIKit, for the app whose view it is about
(`crates/aratu-metal/src/host/several.rs`). A call that comes in the middle of the turn of another app
waits for 5 ms and tries again. On Android each app has a bell and an alarm in the looper of the thread,
which say whose turn it is (`crates/aratu-android/src/turns/several.rs`), and a call in the middle of
another turn rings the bell.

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

`hosted` turns it on, and only `--library` does. Without it `AppId` is an empty type, and a turn is
nothing.

## Alternatives Considered

### A graph of signals for each app

What Flutter does: each of its engines has an isolate, and two screens tell each other things through the
app around. It would be less code here. But a `thread_local!` with a signal in the code of an app would
belong to the one that asked first, and two stores for `persisted` would write one file.

### A thread for each app

UIKit is on the main thread, and an app that is not would wait for it at each touch, each layout and each
question of VoiceOver.

### One app at a time, which hands over

What an app by itself has on the main thread of Android (ADR-0117). One that is covered ends, with its
state saved, and two beside each other are not possible.

### The controller in Swift

The library would need a Swift compiler of a version close to that of the app, and a module that stays
stable between them. Objective-C needs neither.

## Consequences

### Positive

- An app that is alone pays next to nothing. `examples/starter`, as it ships for an iPhone, has 787,532
  instructions and had 787,528: none of the four is in a frame. The library of `examples/mail` for Android
  is 5 KB larger than its 4.2 MB, as a turn says whose it is, and what an app leaves to the main thread
  for whom it acts.
- In the app in Swift of `examples/notes/ios`, on the simulator of an iPhone with iOS 27.1 (M4, with other
  work on it), the first screen takes the main thread 30 to 60 ms, and the next ones 10 to 28. Each takes
  1 MB. The first one took 120 to 260 ms before the code of the keyboard was left for later (ADR-0044).
- On the emulator of Android 17 at 120 Hz, on the same computer, an activity with the notes is on the
  screen 34 ms after it is started (median of 18, by the system's `Displayed`), and a second and a third
  one take 1.5 and 1.1 MB more. That is as much as with a thread for each.

### Negative

- An app has one library of Aratu. Two would have classes of the same names. Objective-C takes one of them,
  and Gradle refuses both.
- The app around gets larger by the library: for `examples/notes`, with a database, built with
  `--profile ship`, 4.3 MB on iOS and 5.5 MB on Android, which are 3.1 MB to download.
- On Android a screen is a whole activity, and not a part of one: the app draws in the surface of the
  window.
- The `.aar` is for processors of 64 bits, from Android 11 on. An app for other phones asks
  `AratuActivity.isSupported` first.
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
- [Android library](https://developer.android.com/studio/projects/android-library): what an `.aar` has, and
  that its `proguard.txt` is added to the rules of the app.
- [Integrate a Flutter module into your Android app](https://docs.flutter.dev/add-to-app/android/project-setup):
  `flutter build aar`, for a team that builds its app without the tools of Flutter. It makes a repository of
  Maven, and here it is one file.

## References

- [ADR-0117](adr-0117-an-app-inside-of-any-activity.md): An app inside of any activity of Android
- [ADR-0134](adr-0134-sound-and-film-from-the-player-of-the-system.md): Sound and film from the player of
  the system
- [ADR-0044](adr-0044-the-screen-and-the-keyboard-together.md): The screen and the keyboard go together
- `docs/EXISTING_APP.md`, `examples/notes/ios`, `examples/notes/react-native`,
  `crates/aratu-ui/tests/apps`, `crates/aratu-metal/tests/host`, `crates/aratu-android/tests/host`
