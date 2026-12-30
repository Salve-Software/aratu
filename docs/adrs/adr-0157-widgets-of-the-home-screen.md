# ADR-0157: Widgets of the Home Screen, Described in Rust

**Status:** Accepted
**Date:** 2026-12-29
**Version:** 1.0

---

## Context

A widget is seen while its app is closed, and no phone lets an app draw it on the screen. An iPhone takes views of
SwiftUI, from an extension in a process of its own that has little memory and lives for some seconds. Android takes
`RemoteViews`, a list of a few kinds of views that the launcher makes. An app of Aratu has neither, so its widgets had
to be written twice, in Swift (ADR-0142) and in Java, by somebody who knew both, and looked like neither the app nor
each other.

## Decision

### It is an element, in a picture

```rust
aratu::widgets!(look, tide);

fn tide(place: &mut Place) -> Element { … }
```

The function returns what a component does, and is called in an app of its own that nobody sees, on the thread that
wants the picture. It is laid out, comes to rest and is drawn by the processor (ADR-0077), with the clock at the time
at which it will be seen. Next to the picture go what a screen reader says, the color behind it, the link that a tap
opens, the frames of the parts with a link of their own, and when it is another picture.

`look` is the `Config` of the app, for its colors, its font and its languages. The rest of the app is not there: `run`
may start what no widget has time or memory for.

### The phones know it from `Cargo.toml`

They list widgets before anything runs, so `[[package.metadata.aratu.widgets]]` has the name of the function, a title
in each language and the sizes. The macro compares the names with those of the functions, and does not compile if one
is missing on either side. `aratu build` refuses an app for Android whose code has no `aratu::widgets!`.

### On an iPhone, an extension that the tool makes

Its Swift is the same for all apps, but for the list of widgets. The Rust of the app is linked into it once more as a
static library, of which the linker keeps what the widgets need. The view asks for its picture as SwiftUI wants it,
with the size, the scale, the colors and the size of letters that it has then, so that nothing is drawn that is not
shown. The color behind it is given to SwiftUI apart, as the system takes that away on a tinted screen and in StandBy.
The picture keeps the pixels of Rust, for a copy of them would be a seventh of the memory that an extension has.

That library is built for its size, but for what paints. A card of a medium widget takes 0.7 ms so, and not 0.3, which
nobody sees, and it is 29 % smaller.

`changes_at` gives a timeline of twelve pictures at most, so that no process has to start for each. All of them, in
light and in dark colors, took half a second for a small and a large widget. They have 22 MB of memory at most, of the
30 that an extension is said to have, for each is let go before the next one.

### On Android, a class for each

Android knows a widget by a class in the manifest. The tool writes one for each, with nothing in it, below one of the
framework. It draws in the process of the app, which the system starts for that and which has 18 MB then: one picture
for each size that the launcher tells, in light and in dark colors, so that the launcher takes another one without
asking. Parts with a link are clear views over the picture. It is drawn again as the language, the clock or the time
zone is another one, which Android does not do by itself, and at `changes_at` by an alarm that wakes no phone.

Some launchers tell of another size than a widget has. The picture is centered then, and never stretched, on the color
behind it. From Android 15 on, the list in which a user looks for widgets shows a picture too.

### What it shows is given to it

`put` writes a value as a file where both find it, and `get` reads it: in an App Group on an iPhone, whose name the tool
writes into the app and the extension, and in the files of the app on Android. It is written on a thread of its own. The
phone is told of it when it is another one than before, half a second later at most, so that a field that gives each
letter does not have each one drawn. While nobody sees the app it is told at once, as the process may be stopped.

`shown` has a widget in a test, as `Headless` has an app.

## Alternatives Considered

- **Views of the systems, made from the elements.** Texts could count seconds by themselves then, and buttons do
  something without opening the app. But it is a second and a third way to lay out, to write letters and to draw, and
  what the launcher of Android has can do less than an element says. The picture is the same on both, and as in the app.
- **A picture that the app draws and leaves there**, so that the extension has no Rust. It is as small as an extension
  can be, and wrong as soon as the clock, the colors, the size of letters or that of the widget is another one while
  the app is closed.
- **The app itself, run unseen as for a `refresh`** (ADR-0153). A widget would know its signals and its database. What
  an app does as it starts is more than an extension may take, and on an iPhone its files are out of reach.

## Consequences

### Positive

- One function of the app, for both phones, and nobody writes Swift or Java.
- An app without the feature has nothing of it.

### Negative

- An app with a widget is larger: by 82 KB on Android, and on an iPhone by the extension, which has 2.2 MB for the
  shopping list, whose app has 4.1.
- Nothing in it moves or counts by itself, and what is tapped opens the app.
- For a phone, the App Group and the extension have to be known to Apple, and the extension needs a profile of its own.
- `aratu build ios --library` has no widgets: an extension is of the app that is around it.
- An app that was made larger or smaller by the letters of its user on Android is drawn with the old ones until
  something else has it drawn again.

## Prior Art

- [WidgetKit](https://developer.apple.com/documentation/widgetkit/keeping-a-widget-up-to-date), by Apple: a timeline of
  what is seen when, and a budget of 40 to 70 reloads a day.
- [App widgets](https://developer.android.com/develop/ui/views/appwidgets/layouts) of Android, for the views of each
  size and the pictures for light and dark.
- [react-native-android-widget](https://saleksovski.github.io/react-native-android-widget/): the views of React Native
  as an image in a widget, with clear parts to tap. Its list of limits is where the sizes that some launchers tell
  wrong are known from.
- [home_widget](https://pub.dev/packages/home_widget) of Flutter: what is saved under a name by the app, for a widget
  in Swift or Kotlin that is told to update.
- [expo-widgets](https://docs.expo.dev/versions/latest/sdk/widgets/): a function that runs apart from the app, with what
  it is given and nothing else, listed in the configuration of the app; it makes views of SwiftUI and Compose.

## References

- [ADR-0077](adr-0077-a-scene-drawn-by-the-processor.md), ADR-0142 (extensions), ADR-0153 (what is done while nobody
  sees the app)
- `crates/aratu-widgets`, `crates/aratu-ui/src/images/picture/apart.rs`, `crates/aratu-cli/src/widgets.rs`,
  `crates/aratu-cli/templates/widgets`, `examples/shopping/src/widget.rs`
