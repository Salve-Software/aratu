# Aratu

A mobile UI framework in Rust, from engine to app, built to beat native in benchmarks.

The aratu is a crab of the Brazilian mangroves, known for its agility. Rust's mascot is also a crab.

<img src="docs/assets/mail.png" width="800" alt="The mail example: the inbox and a message on iOS,
and the inbox on Android">

`examples/mail`, from the same code: the inbox and a message on the iOS simulator, and the inbox on
an Android emulator.

## Status

Early prototype. It builds multi-screen apps with layout, text, images, touch, long lists, text
input and navigation, runs on macOS, on the iOS simulator and on an Android emulator, and has been
measured against AppKit on the Mac and against UIKit, SwiftUI and Android Views on a simulator and
an emulator. It has not been measured on a phone, and still lacks much of what a real app needs:
accessibility on Linux and Windows, native views inside a screen. Progress is in
[`docs/ROADMAP.md`](docs/ROADMAP.md).

What works today:

- **Scene.** Retained and columnar, it knows what changed since the last frame. With a static screen
  the process sleeps.
- **Drawing.** Rectangles, images and glyphs, clipped, faded, scaled and turned by layer, one draw
  call per layer. On macOS and iOS a small, calm scene is shown as compositor layers and a busy one
  through Metal; on Android, through Vulkan; elsewhere, through wgpu.
- **UI.** Fine-grained signals and flexbox. A component runs once, and a change runs only the
  closures that read what changed. Colors may follow the system's light or dark appearance, and
  text is as large as the user asks.
- **Work.** Futures run on the UI's thread, where signals are, and end with the part of the screen
  that asked for them. What computes or waits goes to other threads. Requests over HTTP go by the
  system, with its cache, its proxies and its trust.
- **Text.** Shaping, line breaking, weights, ellipses, emoji and the platform's fallback fonts, from
  a glyph atlas that grows and collects. Words in bold, links and icons in the middle of a paragraph.
  The system's font looks and measures as in UIKit, as do its monospaced, serif and rounded ones, and
  an app may bring its own. Of a long page only what is near sight is drawn, and an edit lays out only
  the line it changed.
- **Lists.** Virtualized, with fixed, supplied or measured row heights and sections whose headers
  may stay at the top; coasting and elastic edges as each platform has them; pages to swipe
  through. With a key for each row, rows close the gap one leaves and make room for one that comes.
  Once the finger lets go, Core Animation or a drawing thread takes the list along: a fling needs the
  app about ten times instead of four hundred, and goes on if the app is busy.
- **Images.** From memory, files or addresses, whatever the system reads, HEIC and WebP among them,
  upright and in sRGB, made as large as they show and finer when an element grows. SVG too, in its own
  colors.
- **Icons.** An SVG, filled or stroked, set as a letter is: in the color of the text, at any size, in
  the same draw call.
- **Input.** Each finger by itself, with taps, presses, long presses and pans that share it with
  scrolling; two that pinch, as a trackpad does, and an element that enlarges as a photo; text
  fields of one line or many with the platform's keyboard, autocorrection, compositions, secure
  entry, and handles, loupe and menu to select, copy and paste; texts that are selected and copied
  but not written; a focus the app can give. The screen goes up and down in the same frames as the
  keyboard, and scrolls after the caret.
- **Navigation.** A stack of screens moved by one number, with a finger or the system going back.
- **Life.** Whether the app is in front, behind or out of sight, as a signal; out of sight it gives
  memory back, and texts it keeps come back if the system ends it there.
- **Animation.** Easing and springs that keep their speed when they change course, or take a
  finger's. Elements spring to the place and the size layout gives them, and content comes and
  leaves. What only moves is worked out ahead and needs no frames from the app.
- **Accessibility.** VoiceOver, on phones and on macOS, and TalkBack read what the elements say, in
  order, and whether they are checked, off, picked or a value to adjust; they turn pages, activate,
  step and write, and so do tools that test apps. It costs nothing while nobody reads.
- **Platforms.** A UIKit host on iOS, an AppKit one on macOS, and an activity and an event loop of
  its own on Android, in an APK built without Gradle. Links open the app on all three.
- **Tracing.** Each frame and its parts in Perfetto and Instruments, at a few nanoseconds a part
  while nothing records.

## Against native

The inbox of `examples/mail` against the same one in UIKit and in SwiftUI, on the iOS simulator
(M4, medians of five runs; [conditions and ranges](docs/benchmarks/2026-12-21-ios-inbox.md)):

| | Aratu | UIKit | SwiftUI |
| --- | ---: | ---: | ---: |
| CPU while the list coasts, ms a second | **3.0** | 33.9 | 46.9 |
| CPU opening and closing messages, ms a second | **3.0** | 36.9 | 57.9 |
| Peak memory, MB | **15** | 22 | 26 |
| Launch to first frame, ms | **881** | 961 | 1,100 |

And against a `ListView` in Android Views, on the emulator
([conditions and ranges](docs/benchmarks/2026-12-21-android-inbox.md)):

| | Aratu | Views |
| --- | ---: | ---: |
| CPU for each frame of the list coasting, ms | **1.8** | 14.3 |
| Start, ms | **234** | 244 |
| Memory, PSS, MB | 20.2 | **15.4** |

Of that memory the emulator's Vulkan driver holds about 11 MB in Aratu's process, and Aratu and the
app 1.3.

A text of 100 KB scrolled on macOS, against the same one in an `NSTextView`, and written in, a
character a frame ([conditions and ranges](docs/benchmarks/2026-12-21-macos-long-text.md)):

| | Aratu | `NSTextView` |
| --- | ---: | ---: |
| Main thread per frame, scrolling, µs | **105** | 1,983 |
| Process CPU for 600 frames of it, ms | **290** | 1,500 |
| Main thread per frame, writing, µs | **243** | 1,205 |
| Peak memory, writing, MB | 30 | **25** |

Sixty cards shuffled, added and taken, on the iOS simulator and the Android emulator
([conditions and ranges](docs/benchmarks/2026-12-21-phones-cards.md)):

| | Aratu | Native |
| --- | ---: | ---: |
| iOS, `UICollectionView`: CPU, ms a second | **8.0** | 15.0 |
| iOS, SwiftUI: CPU, ms a second | **8.0** | 105.7 |
| Android, `TransitionManager`: CPU for each frame, ms | **1.6** | 11.6 |

The same text thrown on the iOS simulator and on the Android emulator
([conditions and ranges](docs/benchmarks/2026-12-21-phones-long-text.md)):

| | Aratu | Native |
| --- | ---: | ---: |
| iOS, `UITextView`: CPU, ms a second | **4.0** | 148.6 |
| iOS, a `UILabel` for each paragraph: CPU, ms a second | **4.0** | 34.9 |
| the same: peak memory, MB | **18** | 161 |
| Android, `TextView`: CPU for each frame, ms | **5.8** | 25.5 |
| the same: memory, PSS, MB | 30.0 | **18.0** |

## Running

Requires stable Rust (1.95 or newer).

```sh
cargo run -p mail --release                               # an inbox: open, answer, go back
cargo run -p article --release                            # read 100 KB of text
cargo run -p article --release -- --edit                  # write in it
cargo run -p cards --release                              # shuffle cards, tap one to take it
cargo run -p photo --release -- --file photo.jpg          # pinch or tap twice to enlarge
cargo run -p tiles --release                              # tap a tile
cargo run -p list --release                               # scroll 10,000 rows and tap one
cargo run -p list --release -- --variation 32              # alternate 64 and 96 points
cargo run -p list --release -- --variation 32 --measure    # measure the same rows as they mount
cargo run -p list --release -- --sections                 # section headers and scroll shortcuts
cargo run -p search --release                             # find names among 100,000 as you type
cargo run -p rects --release                              # drag a quad; scroll to move everything
cargo run -p rects --release -- --auto --frames 600       # benchmark: prints the report
cargo run -p rects -- --screenshot quads.png              # one frame, without opening a window
cargo test --workspace
sh crates/aratu-vulkan/test.sh                            # Vulkan, on the emulator's drivers
sh crates/aratu-metal/test.sh                             # an app used as VoiceOver does, simulated
sh crates/aratu-android/test.sh                           # as TalkBack does, on a device or emulator
python3 bench/run.py                                      # compares against AppKit
python3 bench/ios/run.py                                  # against UIKit and SwiftUI, simulated
python3 bench/android/run.py                              # against Views, on a device or emulator
xcrun xctrace record --template Logging --env ARATU_TRACE=1 --launch -- target/release/list
                                                          # a frame's parts in Instruments
sh examples/mail/ios/bundle.sh                            # an .app for the iOS simulator
sh examples/mail/android/bundle.sh                        # an .apk, with the NDK and SDK tools
```

## A component

```rust
fn tile(on: Signal<bool>) -> Element {
    row()
        .size(44.0, 44.0)
        .radius(10.0)
        .background(move || if on.get() { LIT } else { DIM })
        .on_tap(move || on.update(|lit| *lit = !*lit))
}

fn counter(lit: Memo<usize>, total: usize) -> Element {
    text(move || format!("{} of {total} lit", lit.get())).font_size(14.0)
}
```

Each function runs once, when the screen is mounted. When a signal changes, only the closure that
read it runs: the color of that tile, the text of that counter. The rest of the screen is not
touched.

A search that waits for a pause in the typing, and never holds up a frame:

```rust
effect(move || {
    let words = words.get();
    spawn(async move {
        sleep(Duration::from_millis(150)).await;
        found.set(background(move || search(&words)).await);
    });
});
```

The effect runs again for each letter, and the search it asked for before is dropped.

## Against AppKit

Measured on a MacBook M4 against AppKit apps made of `CALayer`s, 600 frames at 120 Hz, median of 3
runs. A signal, not a verdict: one Mac, no phone yet. Method, raw data and where we lose are in
[`docs/benchmarks/`](docs/benchmarks).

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

Aratu is ahead on process CPU, main-thread work and time to first frame in all twelve cases of the
three suites. It gets there by choosing per scene: a small, calm scene is shown as compositor
layers, with no GPU work in the process; a large or busy one is drawn with Metal
([ADR-0009](docs/adrs/adr-0009-presenting-through-compositor-layers.md)). A list mounts only the
rows near the view and scrolls by moving one layer
([ADR-0012](docs/adrs/adr-0012-scrolling-as-a-layer-offset.md)).

Where it still loses: peak memory in eight of the twelve cases (19 to 24 MB against 17 to 18 MB
on layers, about 130 MB against 17 to 27 MB once Metal is in use), and frame interval p99 on the
small scenes and in the list, by 0.03 to 0.44 ms.

## Inside

| Crate            | Role                                                       |
| ---------------- | ---------------------------------------------------------- |
| `aratu-scene`    | what is on screen, in columns, and what changed            |
| `aratu-reactive` | signals, memos and effects                                 |
| `aratu-ui`       | elements, scrolling, lists and reactive properties         |
| `aratu-layout`   | flexbox, laying out again only what a change reaches       |
| `aratu-net`      | requests over HTTP, and the contract of whoever sends them |
| `aratu-text`     | shaping and rasterization of glyphs into the scene's atlas |
| `aratu-vector`   | shapes: outlines, strokes, SVG, gradients                  |
| `aratu-render`   | the contract of a GPU backend and the pixel tests          |
| `aratu-metal`    | Apple backends (Metal, compositor layers) and the iOS host |
| `aratu-vulkan`   | Vulkan backend, for Android                                |
| `aratu-wgpu`     | wgpu backend, for the other platforms                      |
| `aratu-android`  | the Android activity, and the bridge to it                 |
| `aratu-shell`    | window, input and the decision of when to draw             |

The decisions are in [`docs/adrs/`](docs/adrs), and the code conventions in
[`docs/contributing/`](docs/contributing).
