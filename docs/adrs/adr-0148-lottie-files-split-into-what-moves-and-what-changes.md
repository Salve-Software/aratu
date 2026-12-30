# ADR-0148: Lottie Files Split into What Moves and What Changes

**Status:** Accepted
**Date:** 2026-12-28, amended 2026-12-30
**Version:** 1.1

---

## Context

Designers hand over animations as Lottie files, JSON that After Effects and other tools write: a check mark that draws
itself, a boat that rocks while something loads, a scene of sixty layers. An app should show one as easily as an
image.

A file is a tree of layers. Each has a transform, shapes, masks and a time of its own, and any number in it can have
keyframes. Players go one of two ways. They evaluate the whole tree on the main thread and draw all of it in each
frame, or they translate each layer into animations of Core Animation, which only Apple systems have.

Most of what is in such a file only moves, turns, grows or fades. A track says that, and the compositor plays a track
without a frame of the app (ADR-0034).

## Decision

### The app gives the file, and says how it plays

`aratu-lottie`, behind the feature `lottie`, has one function:

```rust
lottie(include_bytes!("saved.json")).width(96.0).label("Saved").on_end(leave)
lottie(LottieSource::url(address)).looping().playing(is_sending).color("Sail", theme::accent)
lottie(BOAT).progress(pulled)
```

It plays once, when it comes into view. `looping`, `speed`, `between` and `playing` change that, and `progress`
follows a value instead of the time. It has the size that the file says, but is never wider than its parent.

### A file is split into sprites

Each layer, and each group of shapes with a transform of its own, is a **sprite** if it can be one. The reader of the
keyframes knows whether what is in it changes in its own coordinate space during the part that is played:

- **It never does.** It is painted once, at the largest scale at which it shows, with a clear pixel around it. A
  matrix moves it, and an opacity shows, fades and hides it.
- **It does**: a path changes its form, a trim runs along a line, a color turns into another. It is a drawing of its
  own, painted again where it changes, and not while it stays the same.

Neighbors that move together are one sprite, and sprites that look the same share one picture. A file has at most 64
sprites, with at most four times the pixels of the whole picture. What is beyond that is painted together, in place.
Of a background that is wider than the picture, only the part that is ever visible is a sprite.

The sprites together are the whole again. Each test that draws something draws it twice, all at once and sprite by
sprite, and compares the pixels.

### The compositor plays while no drawing changes

A signal that moves one thing and draws another used to keep both on frames. A drawing can now say whether it is still
the same (`alike_while`). The host asks that for the steps ahead: the tracks play up to the first step at which it is
not, and the app wakes in time to go on with frames, in which everything is in step.

A loop of up to ten seconds without drawings that change is one track, which repeats for an hour. So its length is
exactly that of the file.

### Core Animation draws plain shapes that change

On Apple systems a drawing of fills and strokes in plain colors has no picture. Its layer has the outlines, and a
track has them along the time (ADR-0034). So a check mark that draws itself, or a ring that loads, needs no frame of
the app there. Gradients, masks and very large outlines are painted by the app, as everything that changes is on
Android.

This is what the Core Animation engine of `lottie-ios` does with whole files. Here it is only for the sprites that
change, and by samples of what this crate draws and not by the keyframes of the file, so both ways look the same.

### Where the app paints, only what is new is painted

The canvas compares a drawing with the one before it, and paints the part that changed. A trimmed line is therefore
cut at fixed places along its way, sixteen for each curve: from one frame to the next, only the pieces at its two ends
are others. On a Mac M4 a frame of the ring, 900 pixels wide, takes the app 32 µs that way, and 78 with the line in
one piece. A canvas is painted in the memory of its image, and not copied into it (ADR-0085).

### A color is for a name, or for the end of a path, since version 1.1

After Effects gives its shapes names, so a file has a `Fill 1` in each of its groups. `color("Fill 1", …)` is for all
of them, and `color("Boat/Hull/Fill 1", …)` for one: the names of what is around it, from the outside in.

- The last names of a path are enough, without a sign for what comes before. Between them none can be left out, or two
  shapes at different depths could not be told apart. What has no name in the file is not counted.
- A text that is a name in the file means that name, as before, also if it has the `/` in it. In a path such names are
  found too, as each shape asks from its own name outwards whether the text ends so.
- A composition that is shown twice is at two paths, so each copy can have its own colors.
- The rule for each fill and stroke is found once, as the file is loaded. A frame reads it from a list, where it
  compared the names of each group before. Five paths take 16 µs in the harbor, on the thread that loads it, and
  painting a frame takes no longer than it did.

### What has ended, is paused or has to be still is one picture

It is painted at the pixels of the screen, by another thread, and the sprites are released. Out of view an animation
is paused where it is, and costs nothing.

With less motion, an animation that plays once shows its last frame, and its end is told at once. A loop shows the
frame at the marker `reduced motion`, or the one that covers the largest area.

### What is not drawn is told by its name

These are not drawn: expressions, effects, layer styles, blend modes, text animators, 3D rotations, conic gradients,
twists, puckers and what else bends a path, images that are SVG, and fonts that are not in the file, whose texts use the
font of the app.
In development each is printed once, with its layer, and `LottieFile::not_drawn` lists them for a test. A marker or a
name that the file does not have is printed too, with those that it has.

### An own JSON reader

It makes one flat list of the values, in which an array knows where it ends, so unused parts are skipped in one step.
It does not recurse, so no file is nested too deeply for it. What a file leaves out has the default that the schema of
the format names. What it takes to read a file, in microseconds on a Mac M4, the middle of 21 runs of a release build:

| File | Here | `serde_json` | `velato` 0.13 | `lottie-ios` | `lottie-android` |
|---|---|---|---|---|---|
| A check mark, 2.3 KB | 14 | 20 | 68 | 138 | 336 |
| A ring, 1.6 KB | 10 | 14 | 47 | 93 | 218 |
| A boat, 5.4 KB | 28 | 42 | 144 | 320 | 192 |
| A harbor of 63 layers, 86 KB | 451 | 693 | 2,342 | 5,216 | 1,777 |

With `serde_json` that is only the tree of its values, and with the others all that they keep of the file.
`lottie-ios` ran in a simulator and `lottie-android` in an emulator of the same Mac, and the number is the least of
fifteen or thirty. `cargo test --release -p aratu-lottie time_ -- --ignored --nocapture` prints those of this crate,
and what it takes to paint a frame.

A file of up to 4 KB with few layers and no repeaters is loaded in the frame that shows it, as that takes less than a
tenth of a millisecond. Any other is loaded by another thread. Its element has the right size from the first frame on,
as that is at the start of the file, unless the file has yet to come from a server. Elements that show the same file
share what was read, and the pictures.

There are limits for a hostile file: 32 MB, 4,096 layers, each counted as often as it is shown, compositions nested 24
deep, 16 million pixels of images, and 400,000 corners of outlines in a frame. A test reads 2,000 damaged copies of a
file that has everything.

### Texts are outlines

A file can contain the outlines of its glyphs. Without them, a text uses the outlines of the font of the app, which is
told.

## Alternatives Considered

- **`velato`**, which reads this format for the renderer `vello`. By its own list it has no texts, no images and no
  positions with separate axes, and it reads five times slower than the reader here.
- **One canvas for everything**, painted again in each frame. It is a complete player with half of the code, and what
  a file falls back to when it is too large to split. At the size of the file and 3 pixels a point, a frame of the
  harbor takes 2.1 ms that way on a Mac M4, and one of the boat 0.13 ms. Split, the harbor has 0.06 ms of painting
  left, and none where the compositor draws shapes, and the boat has none.
- **Each layer as animations of Core Animation**, as `lottie-ios` does. It has no equivalent on Android, and what it
  does not support falls back to the main thread, or looks different.
- **Frames painted ahead**, for loops. At 60 a second and 3 pixels a point, a ring of 64 points that turns in 1.5
  seconds takes 13 MB.
- **A video.** Not every phone plays one with transparency, it cannot follow the theme, and it is larger.
- **Signs for any name and for any number of them in a path**, as other players have. The name alone is for all of that
  name, and that of a layer for all that is in it.

## Consequences

### Positive

- With an app that shows one looping file 360 points wide, 2026-12-29, release builds, in milliseconds of processor
  time a second, for the app and for the process that composes the screen:

  | On a simulated iPhone (iOS 27.0) | Here | `lottie-ios`, Core Animation | `lottie-ios`, main thread |
  |---|---|---|---|
  | A check mark | 0 + 71 | 0 + 63 | 12 + 31 |
  | A ring | 0 + 68 | 0 + 61 | 16 + 51 |
  | A boat | 0 + 77 | 0 + 67 | 15 + 58 |
  | A harbor of 63 layers | 0 + 103 | 0 + 189 | 49 + 122 |

  | On an emulated phone (Android 17), with the memory of the app | Here | `lottie-android` |
  |---|---|---|
  | A check mark | 258 + 195, 54 MB | 446 + 169, 26 MB |
  | A ring | 122 + 149, 57 MB | 630 + 228, 27 MB |
  | A boat | 79 + 159, 45 MB | 610 + 218, 21 MB |
  | A harbor of 63 layers | 121 + 125, 48 MB | 973 + 165, 22 MB |

  The players were shown in turns in the same app, each time for three seconds. The numbers are the middle of nine
  such times for the first two columns of the iPhone, of four for its last one, and of three on Android. The simulator
  showed 60 frames a second of each, and the emulator some 40 here and 27 to 36 of `lottie-android`.
- The compositor of the simulator is slow with pictures in surfaces (ADR-0035). It takes 3.4 million instructions for
  a frame of the boat, and 1.6 with plain images, where that of macOS takes 0.5 and 0.4. So Core Animation of macOS 26
  composed the layers of both players as well, with all their animations and without a window. In million instructions
  a frame, which do not depend on what else the Mac does:

  | | A check mark | A ring | A boat | A harbor of 63 layers |
  |---|---|---|---|---|
  | Here | 1.4 | 0.9 | 0.5 | 2.8 |
  | `lottie-ios`, Core Animation | 2.0 | 2.1 | 2.0 | 11.8 |

- When such a file begins, its first frames keep the main thread of the iPhone busy for 1.4, 1.8, 1.7 and 12 ms at a
  stretch, in the order of the table, of which the tap that shows it takes 0.4. With the Core Animation engine of
  `lottie-ios` it is 3.0, 1.5, 3.3 and 22 ms, and with that on the main thread 2.0, 1.0, 2.3 and 21, before it goes on
  to work in each frame. These are the middle of six starts, in processor time, on a Mac that did other work as well.
- An app with one file has a library that is 443 KB larger on Android and 446 on an iPhone, of which 94 are what paints
  any canvas. What downloads a file comes with `LottieSource::url` (ADR-0154), and an app without Lottie has nothing of
  it.

### Negative

- Expressions, effects, blend modes, text animators and `.lottie` archives are told and not drawn.
- On Android, Linux and Windows what changes its shape is painted by the app in each frame, and so are gradients and
  masks that change everywhere. On Linux and Windows the thread of the app also draws the frames of what only moves
  (ADR-0034).
- The sprites are pictures. Those of the harbor take 11 MB at 400 points and three pixels a point, for as long as it
  plays. On the simulated iPhone the app takes 5 MB more with it than with `lottie-ios`, and as much with the others.
- On Android the app takes more memory than with `lottie-android`, which has no pictures and lets the GPU fill the
  paths in each frame. What the framework holds itself is 18 MB for the check mark, 9 for the ring, 5 for the boat and
  9 for the harbor. A drawing that changes is there twice, once for the thread that paints and once for the one that
  draws. In a new process the check mark takes 35 MB in all, and a box that turns 17. Ten more are for Vulkan, which
  takes over where the processor is late with some frames (ADR-0078), as in a part of these runs.
- It was not tried on a phone in the hand.

## Prior Art

- [Lottie Animation Format, version 1.0.1](https://lottie.github.io/lottie-spec/1.0.1/single-page/), by the Lottie
  Animation Community: what a file means, from its keyframes to its mattes.
- [Lottie Docs](https://lottiefiles.github.io/lottie-docs/), by LottieFiles: what files contain beyond the
  specification, such as texts, repeaters and rounded corners, and how it is drawn.
- [lottie-ios](https://github.com/airbnb/lottie-ios), by Airbnb: its Core Animation engine, which hands all keyframes
  to the system at once and tells which features it does not support. Here the system gets pictures that move, and
  shapes only if they change.
- [lottie-android](https://github.com/airbnb/lottie-android), by Airbnb: `LottieDrawable`, which draws the whole
  composition in each frame. Its
  [`KeyPath`](https://github.com/airbnb/lottie-android/blob/master/lottie/src/main/java/com/airbnb/lottie/model/KeyPath.java)
  is a list of names from the layer inwards, with `*` for one of them and `**` for any number.
- [velato](https://github.com/linebender/velato), by the Linebender project: one of the alternatives.

## References

- [ADR-0034](adr-0034-animations-baked-into-the-scene.md) (tracks), ADR-0069 (canvas), ADR-0107 (long animations)
- `crates/aratu-lottie`, `crates/aratu-ui/src/host/baking/drawings.rs`
- `docs/TOPICS.md`, `examples/samples/src/samples/crossing.rs`
