# A screen in an app that exists

An app in Swift, Kotlin, Java, Objective-C or React Native can have screens made with Aratu among its
own. Such a screen is an app of Aratu as any other, with a `Cargo.toml` of its own: it runs by itself
with `aratu run`, and its tests are those of any app. `examples/notes` is one. In its folder, `ios` is
an app in Swift that shows it, and `react-native` a package that opens it from JavaScript.

An app has one library of Aratu. Several screens go in that one, which chooses by the value that it is
given. The `identifier` in its `Cargo.toml` is not that of the app around.

## 1. What the two tell each other

The app around gives a value as it opens the screen, and hears what the screen answers:

```rust
use aratu::prelude::*;
use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Wish {
    search: String,
}

fn app() -> Element {
    let wish = given::<Wish>().unwrap_or_default();
    let notes = notes_with(&wish.search);
    list_of(notes, |note| note.id, |note| {
        list_row(move || note.get().title).on_tap(move || answer(note.get().id))
    })
}
```

- A value is a text, a number, a boolean, or a list or a map of these. Serde reads it into a type of
  yours, and writes the answer.
- `given` is `None` if nobody gives anything, as in `aratu run`. It is reactive: the app around may
  give something else while the screen is open.
- `answer` may be called many times. The screen stays until the app around closes it.
- In a test `Headless::give(json!({ "search": "beach" }))` is the app around, and
  `Headless::answers::<u64>()` is what it heard.

What to expect of the screen on both phones:

- Under another screen it goes on, and draws nothing.
- Several can be open at once. They share their signals, what is `persisted` and the databases, so what
  is written in one is in the other. Each has its own size, safe area, keyboard and life.
- On its first screen the button of a `page`, `go_back()` and the gesture of the system lead to the app
  around. On the next ones they go back in the `stack`.
- `set_appearance` and `hide_system_bars` are for the screen, and not for the app around it.
- Its files, its databases and its passwords are apart from those of the app around.

## 2. On iOS

```sh
aratu build ios --library
```

It prints the place of `Notes.xcframework`, for phones and simulators, and which keys the `Info.plist`
of the app has to have. The name is that of the package. Another one goes in `Cargo.toml`:

```toml
[package.metadata.aratu.ios]
framework = "TripNotes"
```

In Xcode the framework goes under _Frameworks, Libraries, and Embedded Content_ of the app, as _Embed
& Sign_. The app is for iOS 16 or later. The framework has one class, a view controller like any other:
push it, present it, or add it as a child, as large as you like.

```swift
import Notes

let notes = AratuViewController(value: ["search": "beach"])
notes.onAnswer = { [weak self] answer in
    self?.show(note: answer as? Int)
    self?.navigationController?.popViewController(animated: true)
}
navigationController?.pushViewController(notes, animated: true)
```

In SwiftUI it is a `UIViewControllerRepresentable`, whose `onClose` closes what shows it. All of it is
in `examples/notes/ios/TripView.swift`.

- It opens as it is first shown, and ends as the controller is released.
- The bar of a `UINavigationController` hides while the screen is on top, as a `page` has a bar of its
  own. `showsNavigationBar = true` keeps it.
- The delegate of the notifications stays that of the app.

## 3. On Android

```sh
aratu build android --library
```

It prints the place of `notes.aar`. The file goes in the folder `libs` of the app, and in its
`build.gradle`:

```groovy
android {
    defaultConfig { minSdk 30 }
}
dependencies {
    implementation files('libs/notes.aar')
}
```

Gradle adds the permissions of the screen to those of the app. The screen is an activity, and fills the
window. It opens as any other, with a value, and closes at the first answer:

```kotlin
private val notes = registerForActivityResult(StartActivityForResult()) { result ->
    show(note = AratuActivity.answerOf(result.data) as Int?)
}

private fun chooseNote() = notes.launch(AratuActivity.intent(this, mapOf("search" to "beach")))
```

The answer is `null` if the user went back without one.

The screen is for Android 11 and later, on processors of 64 bits. An app for more phones asks
`AratuActivity.isSupported(this)` before it opens it, keeps its own `minSdk`, and says in its manifest,
with the `identifier` of the screen, that it knows:

```xml
<uses-sdk tools:overrideLibrary="com.example.notes" />
```

### An activity of your own

One that hears many answers, gives another value while the screen is open, or has a superclass of
AndroidX, makes an `AratuDelegate` and passes some calls on to it. An app that is all of Aratu has such
an activity too if a library needs it.

```java
public final class NotesActivity extends ComponentActivity {
    private final AratuDelegate delegate = new AratuDelegate(this);

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(null);
        delegate.setValue(Map.of("search", "beach"));
        delegate.setOnAnswer(answer -> {
            setResult(RESULT_OK, new Intent().putExtra("note", (Integer) answer));
            finish();
        });
        delegate.onCreate(state);
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        delegate.onNewIntent(intent);
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        super.onActivityResult(code, result, data);
        delegate.onActivityResult(code, result, data);
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] names, int[] answers) {
        super.onRequestPermissionsResult(code, names, answers);
        delegate.onRequestPermissionsResult(code, names, answers);
    }

    @Override
    public Object getSystemService(String name) {
        return delegate.getSystemService(name, super.getSystemService(name));
    }
}
```

The last one is for the menus of native views, such as a `Spinner`: without it they are cut where
the view ends.

The app draws in the whole window, so the activity sets no content, and its theme has no title. A
view that it adds after `onCreate` is over the app and gets the touches on it, but is not drawn:
what has to be seen goes in a window of its own, or in the app with `native`.

The app is dark or light as the system is, or as it chooses, whatever the theme of the activity.
`delegate.setOnAppearanceChanged` tells the activity which, so that its dialogs go along.

In the manifest the activity has `android:hardwareAccelerated="false"`. The app and its dialogs are
drawn by the GPU all the same, and with it on every start prepares a renderer of views that nobody
uses, which takes 4 MB.

### On the main thread

The screens have a thread of their own. For code in Java that calls the app and waits for its answer
they can be on the main one, where a handler that takes long holds the views of the system too:

```xml
<application>
    <meta-data android:name="dev.aratu.main_thread" android:value="true" />
```

`delegate.setRunsOnMainThread(true)` before `onCreate` does the same for one activity, and then all of
them need it.

## 4. From React Native

`examples/notes/react-native` is a package with both libraries and a module of 40 lines for each phone.
It works with the new architecture, and was tried with React Native 0.89.

```ts
import { openNotes } from 'notes-screen';

const title = await openNotes({ picks: true });
```

1. Copy the folder to your app, and change the names and what `pack.sh` builds.
2. `sh pack.sh` builds the screen for both phones and puts it in the package.
3. `npm install --install-links ./notes-screen` adds the package to the app. A link to a folder outside
   of it is not enough for Metro.
4. The `Podfile` says `platform :ios, '16.0'`. An app with a `minSdkVersion` below 30 has the
   `overrideLibrary` of above in its manifest, and `openNotes` fails on the phones that cannot show it.

React Native finds the module by itself then. What JavaScript gives is what `given` reads, and the
promise has what the screen answers.

On a Mac with Apple silicon the framework has no simulator for Intel, which a build for release asks for
too: `xcodebuild` gets `ARCHS=arm64`.
