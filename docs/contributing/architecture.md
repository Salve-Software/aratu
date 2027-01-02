# Architecture

A UI framework that draws the whole screen. Its main boundary: **the scene does not know how it is
drawn, and a backend does not know about the app.**

```
app → aratu-ui → aratu-shell → backends → aratu-render → aratu-scene
```

| Crate                 | Contents                                                      | Depends on           |
| --------------------- | ------------------------------------------------------------- | -------------------- |
| `aratu-scene`         | the retained scene in columns, and what changed in it         |                      |
| `aratu-reactive`      | signals, memos, effects, scopes                               |                      |
| `aratu-reactive-c`    | the signals with an interface in C, for other languages       | reactive             |
| `aratu-layout`        | incremental flexbox, in columns                               |                      |
| `aratu-vector`        | paths, strokes, gradients and filters, painted by the CPU     |                      |
| `aratu-svg`           | SVG files read into the drawings of `aratu-vector`            | vector               |
| `aratu-net`           | HTTP types, and the conformance tests of a sender             |                      |
| `aratu-fonts`         | mapped font files, and the font functions of a platform       | scene, vector        |
| `aratu-text`          | shaping, line breaking, glyphs rasterized into the atlas      | scene, fonts, svg    |
| `aratu-image`         | image decoding on worker threads                              | scene, svg           |
| `aratu-render`        | the renderer and its WGSL shaders, for any GPU API            | scene                |
| `aratu-raster`        | a scene drawn by the processor, into memory                   | render               |
| `aratu-surfaces`      | a scene as surfaces that the system's compositor moves        | raster               |
| `aratu-metal`         | Metal and Core Animation; UIKit and AppKit hosts              | render, fonts, net   |
| `aratu-vulkan`        | Vulkan, for Android                                           | render               |
| `aratu-wgpu`          | wgpu, for Linux and Windows                                   | render               |
| `aratu-android`       | the activity, in Java, and its JNI bridge; NDK services       | scene, fonts, net    |
| `aratu-shell`         | one interface to windows, input and frames on every platform  | the backends         |
| `aratu-macros`        | `words!`, which checks what an app says in each language      |                      |
| `aratu-ui`            | elements, gestures, lists, animation, text input              | shell, text, layout… |
| `aratu-components`    | buttons, fields, sheets, tabs… with one theme                 | ui                   |
| `aratu-web`           | the web view of the system as an element                      | ui, system, android  |
| `aratu-system`        | links, sharing, clipboard, photos, kept values and secrets    | ui, android          |
| `aratu-auth`          | signing in with the browser of the system                     | ui, android          |
| `aratu-biometrics`    | the face, the finger or the code of who holds the phone       | ui, system, android  |
| `aratu-notifications` | notifications of the app itself, now and later                | ui, android          |
| `aratu-push`          | notifications that a server sends                             | notifications, refresh, ui, metal, android |
| `aratu-refresh`       | what an app does while nobody sees it                         | ui, metal, android   |
| `aratu-widgets`       | what an app shows on the home screen of a phone               | ui, android          |
| `aratu-transfers`     | files that come and go while the app is away                  | ui, system, metal, android |
| `aratu-camera`        | the live camera as an element, and photos                     | ui, codes, android   |
| `aratu-codes`         | QR codes and bar codes: how they are drawn, and read          | ui                   |
| `aratu-geo`           | a place on the earth, how far it is, a box around several     | nothing              |
| `aratu-location`      | where the phone is, once or as it moves                       | geo, ui, system, android |
| `aratu-maps`          | a map of tiles, its camera, pins, clusters, lines and areas   | geo, ui, system      |
| `aratu-charts`        | charts of lines, areas, bars and parts, and who reads them    | ui, components       |
| `aratu-lottie`        | Lottie files, taken apart into what moves and what changes    | ui, vector           |
| `aratu-writing`       | texts with styles, as Markdown and HTML, and their field      | ui, components, text |
| `aratu-media`         | sounds and films, played by the system, and the lock screen   | ui, system, android  |
| `aratu-microphone`    | records what the user says into a file                        | ui, system, android  |
| `aratu-pdf`           | PDF documents: the pages, which the system draws, and a view of them | ui, system, android |
| `aratu-interpreter`   | runs functions that came as data among those of the program   | nothing              |
| `aratu-patch`         | what changed between two builds, and how an app takes it in   | interpreter          |
| `aratu-updates`       | fetches what changed in the app, begins with it, and goes back | patch, ui           |
| `aratu-explorer`      | uses an app by itself in a test, and says what is wrong       | ui                   |
| `aratu`               | what an app depends on; a feature for each crate from here up | all of these         |
| `aratu-dylib`         | the framework as one library, for apps that reload            | aratu                |
| `aratu-dev`           | messages between `aratu run` and the app                      |                      |
| `aratu-cli`           | the tool: new, build, run                                     | dev, image           |
| `aratu-damage`        | damaged copies of files, for tests                            |                      |
| `aratu-as-data`       | runs a program with each of its functions as data, for tests  | patch                |

Dependencies go in this one direction. `examples/` has the demo apps, which are also benchmark
scenarios, and `examples/support` their command line. `bench/` has the native apps and the scripts.

## Where code goes

- A property that is drawn → a column in `aratu-scene`, its shader in `aratu-render`, and the same
  in `aratu-raster`
- A call to wgpu → `aratu-wgpu`; to Vulkan → `aratu-vulkan`; to winit → `aratu-shell`
- A call to Metal, Core Animation, Core Text, UIKit or AppKit → `aratu-metal`
- A call to Java or the NDK, and all Java → `aratu-android`
- What every backend must do → `aratu-render`: a method of a trait, or a conformance case
- What only a platform knows about fonts → a function of `aratu_fonts::Platform`
- A service of the system → `aratu-system`, or a crate of its own with a feature in `aratu` when it
  brings a dependency, a permission or a change to the manifest
- What the system tells an app, from any of them → `listen_outside`, `ask_outside`, `background_outside`
  or `fact`, by a name, so that a session has it (ADR-0133)
- A framework of Apple that UIKit does not bring along → `load_system_framework` where it is first needed, and
  no `#[link]`: an app would open later for it, whether it uses it or not (ADR-0146)
- An example → `examples/<name>/`: `run` in `lib.rs` takes the arguments, `main.rs` calls it
- A measurement → `docs/benchmarks/`

## Invariants

**Scene**

- The scene depends on no backend. It runs in tests without a GPU (ADR-0002).
- Slots are stable, and their order is the paint order in a layer. A new quad takes the first free
  slot (ADR-0002, ADR-0013). A free slot is an empty rectangle; do not hide a live element that way.
- Position and style are separate columns, because positions change more often (ADR-0002).
- Moving, fading, scaling or rotating a layer writes 40 bytes, whatever is in it (ADR-0039).
- Only what is near the viewport is in the scene: text by rows, images whole (ADR-0040).

**Rendering**

- One renderer and one shader module for every API. A backend adds calls through the traits `Gpu`
  and `Pass` (ADR-0060).
- A backend does work for what changed, never for the size of the scene (ADR-0002, ADR-0009).
- Shaders compile before the first frame. No pipeline is created during a frame.
- Colors blend in gamma space, as in UIKit, Android and browsers (ADR-0003).
- Buffers of a frame belong to the GPU until it finishes; what the next frame changes is copied to
  them before its pass (ADR-0057). Memory from Vulkan is uninitialized: write or clear it first.
- What only moves, scrolls or fades is not drawn again where the system can move it: Core Animation
  (ADR-0009) and, on Android, surfaces that the processor drew (ADR-0078). A GPU is for screens with
  too much to draw in each frame.
- `BoxPlan` picks the cheapest shader for a box and skips what other boxes hide. It never changes
  how the frame looks (ADR-0056).

**Threads**

- On Android the app thread sends the changes of the scene as a message; a render thread draws and
  plays the animations. It starts with the process and outlives the window (ADR-0037, ADR-0057). Its
  screen may change from surfaces to Vulkan and back between two frames (ADR-0078).
- Animations of position, scale and opacity, and flings, are computed ahead and sent as tracks, so
  the app thread can sleep (ADR-0034, ADR-0036). Whatever changes a pane first stops its track.
- A frame starts only if something asked for it: at the vsync, at once after a rest (ADR-0043), or
  right before its deadline to follow a finger closely (ADR-0084). An idle screen does no work.

**UI**

- The layout tree has the only links between nodes; the host keeps no copy (ADR-0054).
- A layout change goes up the tree only while the sizes keep changing (ADR-0054).
- Texts share a cache of shaped words, and an edit lays out only the lines it changed (ADR-0023,
  ADR-0059). Glyphs stay in the order of the text, not in visual order.
- Transitions move panes; they do not run layout (ADR-0032).
- The menus, handles and keyboard of the platform act on a native text field that mirrors ours
  (ADR-0030, ADR-0041).
- UIKit and AppKit call one trait, `aratu_metal::host::Host`, which the shell implements (ADR-0055).

**Sessions**

- An app that gets the same does the same (ADR-0133). What it decides by follows `clock::now`, which stands
  still in a call, and never the order of a `HashMap`.
- What another thread or the system has for an app waits at the gate until a call begins. In the middle of a
  call nothing comes.

**Benchmarks**

- Every example accepts `--auto --frames N` and prints a report, so that the native apps can run the
  same script. The report separates the first frame, which uploads the whole scene.
