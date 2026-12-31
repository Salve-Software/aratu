<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/logo-dark.png">
    <img src="assets/logo/logo.png" width="480" alt="Aratu">
  </picture>
</h1>

A UI framework for iOS, Android and macOS, written in Rust, with its own renderer.

The aratu is a small, fast crab of the Brazilian mangroves. The blades behind its claw are frames.

<img src="docs/assets/mail.png" width="800" alt="The mail example: the inbox and a message on iOS,
and the inbox on Android">

`examples/mail`, from one code base: the inbox and a message on the iOS simulator, and the inbox on
the Android emulator.

## Status

Early prototype. It runs apps with several screens on macOS, the iOS simulator and the Android
emulator. It has been measured against AppKit, UIKit, SwiftUI and Android Views, but not on a
physical phone, and the API still changes.

| | iOS 16 | Android 11 | macOS 13 | Linux, Windows |
| --- | --- | --- | --- | --- |
| Renderer | Core Animation, Metal | surfaces, Vulkan | Core Animation, Metal | wgpu |
| Window and input | UIKit, any view controller | any activity | AppKit | winit |
| Screen reader | VoiceOver | TalkBack | VoiceOver | no |
| Native views, web pages | yes | yes | yes | no |
| HTTP and WebSockets | yes | yes | yes | no |
| Camera, notifications, sign-in | yes | yes | yes | no |
| Notifications from a server | yes | yes | no | no |
| Sound and film | yes | yes | yes | no |

The versions are the oldest that are supported. Purchases inside the app are missing.
[`docs/ROADMAP.md`](docs/ROADMAP.md) lists what is done and what is not.

## Features

- **Reactive UI.** Signals, memos and effects, with flexbox layout. A component function runs once;
  after that, a signal only runs the closures that read it.
- **Rendering.** Rounded rectangles, borders, gradients, shadows, images, SVG and text, on Metal,
  Core Animation, Vulkan and wgpu. A frame uploads what changed, and an idle screen draws nothing.
- **Text.** Shaping, bidirectional text, font fallback, emoji, rich text and custom fonts. The
  system font has the same metrics as in UIKit.
- **Text input.** The keyboard of the platform, with autocorrection, composition, secure entry, and
  its handles, magnifier and menu. The phone fills in passwords and codes, and offers to save what was
  typed. The content moves in the same frames as the keyboard, also when a finger drags it away.
- **Writing.** A field for notes, mails and comments: bold words, headings, lists, boxes to check, links and
  names, with a bar over the keyboard. It is kept as Markdown, and is copied with its styles to other apps and
  from them.
- **Lists.** Virtualized, with fixed, variable or measured heights, sections, sticky headers and
  keyed rows that animate when they are inserted, moved or removed. A conversation starts at its
  end, and follows it.
- **Gestures.** Tap, press, long press, pan and pinch, combined with scrolling, and zoomable views.
- **Animation.** Springs and easing for any property, layout animations, enter and exit transitions,
  and Lottie files. Animations of position, scale and opacity run without the app thread.
- **Navigation.** A stack of screens with the back gesture of each platform.
- **Images.** The formats that the system decodes, from memory, files or URLs, decoded at the size
  they are shown.
- **Components.** Buttons, fields, switches, sliders, tabs, sheets, dialogs, menus, a calendar and
  more in `aratu-components`, with one theme.
- **Async.** Futures that run on the UI thread and are cancelled with the component that started
  them, background work, timers, HTTP through the system, streamed answers and WebSockets.
- **Sound and film.** An episode that goes on out of sight, with its buttons on the lock screen, short
  sounds, films in a feed, and notes that the user speaks. A call, headphones and a lost network are dealt with.
- **Services.** Notifications, the camera, the place of the phone, sharing, haptics, the clipboard,
  photos, files, PDF documents, contacts, the calendar, sign-in with the browser, the face or the finger of the user,
  and secrets.
- **Maps.** Of the images of whoever makes one, drawn by Aratu: pins that are elements, thousands of them
  as clusters, ways and zones, and a camera that flies from place to place.
- **Charts.** Lines, areas, bars, parts of a whole and small lines, from the items of the app: with round
  steps, days and money as the user writes them, and colors that everybody can tell apart. A finger reads
  them, and long data is dragged and zoomed.
- **Accessibility.** VoiceOver on iOS and macOS, and TalkBack on Android.
- **Native views.** `UIView`, `NSView` and `android.view.View` inside the element tree, and web pages in
  `aratu-web`: private ones for a sign-in or a payment, which stop where the app says.
- **In an app that exists.** A screen among those of an app in Swift, Objective-C, Java or Kotlin, with
  the value that it is given and what it answers. Several of them can be open at once on iOS.
- **Widgets.** What the app shows on the home screen of a phone, described in Rust as its screens are, with links
  to its parts.
- **Updates without a store.** What changed in the code of an app, also in Aratu itself, as 1 to 9 KB that phones
  fetch from any address. An interpreter runs those functions alone, and the rest stays as the store gave it out. A
  part of the phones has them first, and an app that breaks goes back by itself.
- **SDKs and extensions on iOS.** Named in `Cargo.toml`, and put in the app and signed by the tool. An SDK is
  loaded after the first screen, so the app opens as fast as without it.
- **App lifecycle.** Dark mode, text scale, links, state restoration and low-memory warnings.
- **Tool.** `aratu new`, `aratu run` with several devices, reloading in half a second and an
  inspector that tells the line of code of each element, `aratu build` for devices and for the
  stores, and `aratu symbolicate` for the reports of crashes.
- **Sessions.** What was done in an app on a phone is played again on a computer, without a window, by
  `aratu replay`: it tells each touch with its line of code, and what it changed. The file is a test.
- **For apps written with AI.** A new project tells an agent how to work on it, `aratu docs` prints
  the guide, an example and every public function, and a test uses the app and takes its picture
  without a window. One more test uses the app by itself, on eight phones, and says what is wrong
  with it, where, and what to do.

## Example

```rust,no_run
use aratu::{Config, Element, Error, column, row, signal, text};

fn counter() -> Element {
    let count = signal(0);
    column()
        .fill()
        .center()
        .gap(16.0)
        .child(text(move || format!("Tapped {} times", count.get())).font_size(24.0))
        .child(
            row()
                .padding(12.0)
                .radius(10.0)
                .on_tap(move || count.update(|count| *count += 1))
                .child(text("Tap me")),
        )
}

fn main() -> Result<(), Error> {
    aratu::run(Config::default(), counter)
}
```

`counter` runs once. A tap changes the signal, which only runs the closure of the first text.

A search that waits for a pause in the typing, on another thread:

```rust,ignore
effect(move || {
    let query = query.get();
    spawn(async move {
        sleep(Duration::from_millis(150)).await;
        results.set(background(move || search(&query)).await);
    });
});
```

The effect runs again for each letter, which cancels the search that it started before.

[`docs/GUIDE.md`](docs/GUIDE.md) builds a first app with three screens, from the installation to the
tests.

## Versions

Each [version](https://github.com/Salve-Software/aratu/releases) has a page with what is new and what an app
has to change. `main` is the last one, and `develop` the next, which has betas once its branch is made.
[`docs/VERSIONS.md`](docs/VERSIONS.md) says what an app can count on.

## Running

Aratu needs stable Rust, 1.95 or newer.

```sh
cargo run --release -p mail        # an inbox: open a message, answer it, go back
cargo run --release -p browser     # a web browser around a native web view
cargo run --release -p views       # native views in a list
cargo run --release -p article     # 100 KB of text; -- --edit to edit it
cargo run --release -p cards       # a grid that animates when it is shuffled
cargo run --release -p list        # 10,000 rows; -- --help for the other kinds of list
cargo run --release -p chat        # a conversation, over a keyboard that is dragged away
cargo run --release -p gallery     # pictures that fly from a grid to a screen and back
cargo run --release -p photo       # a picture to zoom; -- --file photo.jpg for yours
cargo run --release -p drawing     # a chart to read with a finger, rings and a place to sign
cargo run --release -p search      # filters 100,000 names as you type
cargo run --release -p tasks       # a to-do list, with rows to swipe and to put in order
cargo run --release -p shopping    # the app of the guide
cargo run --release -p starter     # what `aratu new` makes
cargo run --release -p components  # a gallery of the components, each beside its code
cargo run --release -p notes       # notes with styles, and a search
cargo run --release -p services    # notifications, camera, sound, sign in, sharing and secrets
cargo run --release -p push        # what a server tells an app, on the phones
```

On the iOS simulator or on Android, which needs the SDK and the NDK, with reloading when a file is
saved:

```sh
cargo aratu run ios -p mail
cargo aratu run android -p mail
```

Tests, and benchmarks against the native toolkits:

```sh
cargo test --workspace
sh crates/aratu-metal/test.sh      # apps driven by VoiceOver and by touches, on the iOS simulator
sh crates/aratu-android/test.sh    # apps driven by TalkBack and by touches, on an emulator
sh crates/aratu-vulkan/test.sh     # the Vulkan backend, on the drivers of the Android emulator
python3 bench/run.py               # AppKit
python3 bench/ios/run.py           # UIKit and SwiftUI
python3 bench/android/run.py       # Android Views
```

## Benchmarks

The reports in [`docs/benchmarks/`](docs/benchmarks) have the method, the raw data and the cases
where Aratu loses. None of them was run on a physical phone.

The public suite [xplat-benchmarks](https://github.com/triniwiz/xplat-benchmarks), on the iOS
simulator and the Android emulator: how many times as long as Aratu each toolkit takes to mount and
to change a screen, over 51 cases ([report](docs/benchmarks/2026-12-23-phones-xplat.md)):

| UIKit | SwiftUI | Compose | Android Views | NitroUI, iOS | NitroUI, Android |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 3.9 | 3.3 | 2.6 | 1.8 | 2.1 | 2.2 |

The inbox of `examples/mail` against the same one in UIKit and SwiftUI, on the iOS simulator (M4,
medians of five runs; [report](docs/benchmarks/2026-12-21-ios-inbox.md)):

| | Aratu | UIKit | SwiftUI |
| --- | ---: | ---: | ---: |
| CPU during a fling, ms per second | **3.0** | 33.9 | 46.9 |
| CPU opening and closing messages, ms per second | **3.0** | 36.9 | 57.9 |
| Peak memory, MB | **15** | 22 | 26 |
| Launch to first frame, ms | **881** | 961 | 1,100 |

The same inbox against a `ListView`, on the Android emulator
([report](docs/benchmarks/2026-12-21-android-inbox.md)):

| | Aratu | Views |
| --- | ---: | ---: |
| CPU per frame of a fling, ms | **1.8** | 14.3 |
| Launch to first frame, ms | **234** | 244 |
| Memory, PSS, MB | 20.2 | **15.4** |

About 11 MB of that memory belong to the Vulkan driver of the emulator, and 1.3 MB to Aratu and the
app.

A text of 100 KB against an `NSTextView` on macOS, scrolled, and edited by one character per frame
([report](docs/benchmarks/2026-12-21-macos-long-text.md)):

| | Aratu | `NSTextView` |
| --- | ---: | ---: |
| Main thread per frame, scrolling, µs | **105** | 1,983 |
| Process CPU, 600 frames of scrolling, ms | **290** | 1,500 |
| Main thread per frame, editing, µs | **243** | 1,205 |
| Peak memory, editing, MB | 30 | **25** |

A grid of 60 cards that are shuffled, added and removed with animations
([report](docs/benchmarks/2026-12-21-phones-cards.md)):

| | Aratu | Native |
| --- | ---: | ---: |
| iOS, `UICollectionView`: CPU, ms per second | **8.0** | 15.0 |
| iOS, SwiftUI: CPU, ms per second | **8.0** | 105.7 |
| Android, `TransitionManager`: CPU per frame, ms | **1.6** | 11.6 |

A fling through a text of 100 KB
([report](docs/benchmarks/2026-12-21-phones-long-text.md)):

| | Aratu | Native |
| --- | ---: | ---: |
| iOS, `UITextView`: CPU, ms per second | **4.0** | 148.6 |
| iOS, one `UILabel` per paragraph: CPU, ms per second | **4.0** | 34.9 |
| the same: peak memory, MB | **18** | 161 |
| Android, `TextView`: CPU per frame, ms | **5.8** | 25.5 |
| the same: memory, PSS, MB | 30.0 | **18.0** |

### Against AppKit

On a MacBook with an M4, against AppKit apps made of `CALayer`s: 600 frames at 120 Hz, medians of 3
runs.

| Element screen (`tiles`), 8 tiles and one label changing per frame | Aratu  | AppKit |
| ------------------------------------------------------------------ | -----: | -----: |
| 180 tiles: time to first frame                                     | 96 ms  | 122 ms |
| 180 tiles: main-thread work per frame, p50                         | 312 µs | 430 µs |
| 180 tiles: process CPU                                             | 0.35 s | 0.38 s |
| 180 tiles: peak memory                                             | 19 MB  | 17 MB  |
| 1,800 tiles: main-thread work per frame, p50                       | 423 µs | 653 µs |
| 1,800 tiles: process CPU                                           | 0.46 s | 0.56 s |

| Loose quads (`rects`): 100,000 in the scene, 1,000 moving per frame | Aratu  | AppKit  |
| -------------------------------------------------------------------- | -----: | ------: |
| Time to first frame                                                  | 126 ms | 728 ms  |
| Main-thread work per frame, p50                                      | 166 µs | 7.2 ms  |
| Process CPU                                                          | 0.55 s | 4.98 s  |
| Frame interval p99                                                   | 8.5 ms | 25.0 ms |

| List of 100,000 rows (`list`) against `NSTableView`, 12 points scrolled per frame | Aratu  | AppKit   |
| ---------------------------------------------------------------------------------- | -----: | -------: |
| Time to first frame                                                                | 118 ms | 141 ms   |
| Main-thread work per frame, p50                                                    | 119 µs | 1,720 µs |
| Process CPU                                                                        | 0.33 s | 1.24 s   |
| Peak memory                                                                        | 19 MB  | 18 MB    |
| Frame interval p99                                                                 | 8.7 ms | 8.6 ms   |

Aratu uses less CPU and starts faster in the twelve cases of these three suites. It uses more memory
in eight of them: 19 to 24 MB against 17 to 18 MB, or about 130 MB against 17 to 27 MB for the
scenes drawn with Metal. The 99th percentile of the frame interval is 0.03 to 0.44 ms longer in the
small scenes and in the list.

## Crates

| Crate | Contents |
| --- | --- |
| `aratu` | what an app depends on |
| `aratu-ui` | elements, state, gestures, animation, lists, requests |
| `aratu-components` | the ready-made components and their theme |
| `aratu-system` | links, sharing, the clipboard, photos, values and secrets kept on the device |
| `aratu-auth` | signing in with the browser of the system |
| `aratu-biometrics` | the face, the finger or the code of who holds the phone |
| `aratu-camera` | the camera, live and for photos |
| `aratu-codes` | QR codes and bar codes, shown and read |
| `aratu-geo` | a place on the earth, and how far one is from another |
| `aratu-location` | where the phone is, once or as it moves |
| `aratu-maps` | a map of tiles, with pins, ways and zones |
| `aratu-media` | sounds and films, also on the lock screen |
| `aratu-microphone` | what the user says, recorded into a file |
| `aratu-pdf` | PDF documents, page by page |
| `aratu-charts` | charts of lines, areas, bars and parts |
| `aratu-lottie` | animations of Lottie files |
| `aratu-writing` | texts with styles, and the field in which they are written |
| `aratu-transfers` | files that come and go while the app is away, and after it has ended |
| `aratu-notifications` | notifications of the app itself |
| `aratu-push` | notifications that a server sends, through Apple and Firebase |
| `aratu-refresh` | what an app does while nobody sees it, now and then or as its server says |
| `aratu-widgets` | what an app shows on the home screen of a phone |
| `aratu-web` | the web view |
| `aratu-interpreter` | runs functions that came as data among those of the program |
| `aratu-patch` | what changed between two builds of an app, as a file that the app takes in |
| `aratu-explorer` | uses an app by itself in a test, and says what is wrong with it |
| `aratu-cli`, `aratu-dev`, `aratu-dylib` | the tool, and the reloading of a running app |
| `aratu-shell` | windows, input and frame scheduling on each platform |
| `aratu-layout` | incremental flexbox |
| `aratu-reactive` | signals, memos and effects |
| `aratu-reactive-c` | the same with an interface in C, for other languages and frameworks |
| `aratu-text` | shaping, line breaking and glyph rasterization |
| `aratu-fonts` | font files, and the font functions of each platform |
| `aratu-vector` | paths, strokes, gradients and filters, painted by the CPU |
| `aratu-svg` | SVG files, read into drawings |
| `aratu-image` | image decoding on worker threads |
| `aratu-net` | the HTTP and WebSocket interface, its protocol and its conformance tests |
| `aratu-scene` | the retained scene and what changed in it |
| `aratu-render` | the renderer and its shaders, for any GPU API |
| `aratu-raster` | a scene drawn by the processor, into memory |
| `aratu-surfaces` | a scene as surfaces that the system's compositor moves |
| `aratu-metal` | Metal and Core Animation, and the UIKit and AppKit hosts |
| `aratu-vulkan` | Vulkan, for Android |
| `aratu-wgpu` | wgpu, for Linux and Windows |
| `aratu-android` | the Android activity, in Java, and its bridge |

## Contributing

[`CONTRIBUTING.md`](CONTRIBUTING.md) says how to build, check and send a change. Design decisions are
in [`docs/adrs/`](docs/adrs), with the papers, specifications and projects that they build on, and
code conventions in [`docs/contributing/`](docs/contributing).

## License

Aratu is licensed under either the [MIT license](LICENSE-MIT) or the
[Apache License, version 2.0](LICENSE-APACHE), at your option.

Unless you explicitly state otherwise, any contribution that you intentionally submit for inclusion
in Aratu, as defined in the Apache License, is licensed under both, without any additional terms or
conditions.
