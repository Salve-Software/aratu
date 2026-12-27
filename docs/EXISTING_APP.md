# A screen in an app that exists

An app in Swift, Objective-C, Java or Kotlin can have screens made with Aratu among its own. Such a
screen is an app of Aratu as any other, with a `Cargo.toml` of its own: it runs by itself with
`aratu run`, and its tests are those of any app. `examples/notes` is one, and `examples/notes/ios` is
an app in Swift that shows it.

An app has one library of Aratu. Several screens go in that one, which chooses by the value that it is
given.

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

## 2. On iOS

```sh
aratu build ios --framework
```

It prints the place of `Notes.xcframework`, for phones and simulators, and which keys the `Info.plist`
of the app has to have. The name is that of the package. Another one goes in `Cargo.toml`:

```toml
[package.metadata.aratu.ios]
framework = "TripNotes"
```

In Xcode the framework goes under _Frameworks, Libraries, and Embedded Content_ of the app, as _Embed
& Sign_. It has one class, a view controller like any other: push it, present it, or add it as a child,
as large as you like.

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

What to expect of it:

- It opens as it is first shown, and ends as the controller is released. Under another screen it goes
  on, and draws nothing.
- The bar of a `UINavigationController` hides while the screen is on top, as a `page` has a bar of its
  own. `showsNavigationBar = true` keeps it.
- On its first screen the button of a `page`, `go_back()` and the swipe from the edge lead to the app
  around. On the next ones they go back in the `stack`.
- Several can be open at once, also beside each other. They share their signals, what is `persisted`
  and the databases, so what is written in one is in the other. Each has its own size, safe area,
  keyboard and life.
- `set_appearance` and `hide_system_bars` are for the screen, and not for the app around it.
- Its files, its databases and its passwords are apart from those of the app around. The delegate of
  the notifications stays that of the app.

## 3. On Android

Another activity shows the screen. It makes an `AratuDelegate`, and passes some calls on to it. An app
that is all of Aratu has such an activity too if a library needs it, as some of AndroidX do. Without one
it runs in `dev.aratu.AratuActivity`.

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

The manifest names the library of the app, without its `lib` and `.so`. The build of the activity
takes that library from `target/aarch64-linux-android/release`, where `aratu build android` leaves
it, and the folder `java` of `aratu-android` and of the features in use.

```xml
<application>
    <meta-data android:name="dev.aratu.library" android:value="notes" />
    <meta-data android:name="dev.aratu.main_thread" android:value="true" />
```

The second line is for code in Java that calls the app and waits for its answer. The app has a
thread of its own without it, and is on the main thread with it, where a handler that takes long
holds the views of the system too. `delegate.setRunsOnMainThread(true)` before `onCreate` does the
same. There the main thread has room for one app: one that is under another activity with an app has
its state kept, and starts from it when it is in front again.

The activity itself has `android:hardwareAccelerated="false"`. The app and its dialogs are drawn by
the GPU all the same, and with it on every start prepares a renderer of views that nobody uses,
which takes 4 MB.
