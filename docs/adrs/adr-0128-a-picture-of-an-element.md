# ADR-0128: A Picture of an Element

**Status:** Accepted
**Date:** 2026-12-27
**Version:** 1.0

---

## Context

An app shares a receipt, a ticket or a score as a picture. Aratu draws all of these itself, also without a
window, as its tests do (ADR-0077), but an app had no way to ask for one. What is shared is seldom what is
on the screen: it has another width, no buttons, light colors, and rows that nobody scrolled to.

A picture must not cost the screen a frame, and its pixels are many. A page of 390 by 5,000 points has
17.5 million of them on a phone, which are 70 MB.

## Decision

### An element is described once more, for the picture

`picture(360.0, move || receipt(order))` takes a width and a function, and is as high as its element. A
component is a function of values, so the one that is on the page also makes the picture. That one is told
only what is different: `.appearance`, `.text_scale`, `.background` and `.pixels_per_point`. All else is as
in the app: its font, languages and theme, the clock and the settings of the user.

### An app of its own makes it, on another thread

Each thread has a tree of its own already, which is how tests run side by side. A picture is mounted in the
tree of a thread of `background`, laid out, drawn by `aratu-raster` with the processor, and taken down. So
the screen is not laid out again, nothing flickers, and the thread of the app only reads how it looks. The
compiler refuses a signal in the function, as it belongs to the thread of the app, and names it.

What a crate keeps for the thread of the app goes along by `carry_to_pictures`. `set_theme` calls it, and so
does a test for its clock and its servers, so an app that has neither pays for nothing.

### It is taken once it has come to rest

The images in it are waited for, up to 20 seconds, and one that does not come leaves its place empty. What
moves is where it goes to, as for a user who asked for less motion. A material, which shows what is behind
it, is a color, as for a user who asked for less transparency. A web page, a film or another view of the
system is not in it.

### No picture has more than 24 million pixels

A higher one is less sharp, and whole. It is what the app that gets it has to hold too: 96 MB. The picture
of a page of 390 by 5,000 points is below that at 3 pixels to a point.

### A PNG is written in strips

`save_to(file)` draws 256 rows, adds them to the file, and draws the next ones over them. No more of the
picture is in the memory. The system writes a JPEG, and wants all of it. The file appears once it is
complete, so an app that still reads the one before has all of that.

### A file is what leaves the app

`share_file`, `copy_image` and `save_to_photos`, of `aratu-system`, take a path. That is also what a camera,
a download and `pick_photos` give, so all of them can be shared, copied and kept.

`save_to_photos` asks an iPhone only to add something, and the user is asked before the first one. The words
for it are in every app with `system`, in 24 languages, as the system ends an app that asks without them.
Android asks nothing: a file goes to an album with the name of the app, and is seen once all of it is there.

## Alternatives Considered

- **A picture of what is on the screen, by an `element_ref`.** It would have what was scrolled out of sight
  neither in a list, whose rows are made as they come near, nor in an image that was never decoded. It would
  also have the finger of the user in it: what is pressed, where a caret stands. What an app wants of its
  screen it can describe.
- **To mount it in the tree of the app, out of sight.** Its layout would be in a frame of the screen, and
  what is reactive in it would run with the rest.
- **To draw it with the GPU.** The processor lays out and draws the ticket below in less than a millisecond.
  A second target would need the queue of the screen, and a copy back.
- **The whole picture in the memory, and then the file.** It was the first version. A receipt of 22 million
  pixels took the process to 124 MB, and left it there: the allocator of macOS keeps what is freed for the
  next one that is as large. In strips it is 9 MB.
- **A faster compression.** `fdeflate` takes a seventh of the time, and its files are twice as large. A
  picture is written once and sent over a network.
- **Functions that take an image**, such as `share_image(image)`. Each would write a file for itself, under
  a name that the app does not know, and somebody has to read "Receipt 2041.png" in their mail.
- **A crate for the photos**, as each service with a permission has one (ADR-0069). The share sheet of an
  iPhone offers to save an image too, so the words have to be where `share_file` is.

## Consequences

On a MacBook M4, in the simulator of an iPhone with iOS 27 and the emulator of a Pixel 10 with Android 17.
The ticket is 320 points wide with five lines of text, and the receipt has 60 rows:

| | iOS | Android |
| --- | ---: | ---: |
| The thread of the app, for each picture | 0.3 to 9 µs | 0.5 to 52 µs |
| A ticket of 960 x 519 and of 840 x 451 pixels, the first one | 3.7 ms | 9.0 ms |
| The same, from the tenth on | 0.4 ms | 0.4 ms |
| A receipt of 1,080 x 5,748 and of 945 x 4,954 pixels | 1.5 to 5.9 ms | 1.8 to 23 ms |
| The ticket in a file | 4.3 to 9.9 ms | 3.4 to 7.6 ms |

The first one in a while also loads the fonts of its thread. A file takes its time to be compressed: 70 ms
for 6.4 million pixels, on another thread. An iPhone gets an image for its clipboard on one too, as the
pasteboard took 3.8 ms for the ticket.

- **An app grows by the renderer for the processor only if it makes pictures**: 121 KB for Android, where the
  renderer is there already, and 200 KB for iOS. What the tests need, a clock and servers for the other
  thread, made it visible that an app for Android had such things in it. `OfTests` leaves them out: the
  library of `examples/services` has 68 KB less, and of a page with a button 23 KB, both built with
  `--profile ship`.
- **The images of a server are asked for again**, by another thread that has none of those of the app. The
  cache of the system answers for most of them, and without a network they are missing.
- **What an app keeps in a thread local or in a `context` is not in the function.** It is given as a value.
- **In a test the user lets nothing be added to the photos** until `answer_requests_with` says so, as with
  every other permission. On Android they are never asked.
- **Every app with `system` says why it adds to the photos**, also one that never does.

## Prior Art

- [ImageRenderer](https://developer.apple.com/documentation/swiftui/imagerenderer) of SwiftUI: a view is
  described for the picture, with a size and a scale of its own. It has a placeholder where a view is not
  drawn by SwiftUI itself.
- [toImage](https://api.flutter.dev/flutter/rendering/RenderRepaintBoundary/toImage.html) of Flutter,
  [GraphicsLayer](https://developer.android.com/develop/ui/compose/graphics/draw/modifiers#composable-to-bitmap)
  of Compose and [react-native-view-shot](https://github.com/gre/react-native-view-shot): the alternative,
  a picture of what was painted on the screen. The last one makes a scroll view as large as its content for
  a moment, and does not wait for images.
- [Access media files from shared storage](https://developer.android.com/training/data-storage/shared/media):
  no permission for the files that an app adds itself, and `IS_PENDING` while one is written.
- [NSPhotoLibraryAddUsageDescription](https://developer.apple.com/documentation/bundleresources/information-property-list/nsphotolibraryaddusagedescription)
  and [Delivering an Enhanced Privacy Experience in Your Photos App](https://developer.apple.com/documentation/photokit/delivering-an-enhanced-privacy-experience-in-your-photos-app):
  an app that only adds photos asks for no more than that.

## References

- [ADR-0069](adr-0069-services-of-the-system-in-crates-of-their-own.md),
  [ADR-0077](adr-0077-a-scene-drawn-by-the-processor.md), [ADR-0112](adr-0112-images-for-the-app-itself.md)
- `crates/aratu-ui/src/images/picture.rs` and its folder, `crates/aratu-image/src/png_rows.rs`,
  `crates/aratu-ui/src/of_tests.rs`, `crates/aratu-system/src/photos.rs`,
  `crates/aratu-system/java/dev/aratu/system/Photos.java`
- `examples/samples/src/samples/receipt.rs`, which `aratu docs receipt` prints, and
  `examples/services/src/pictures.rs`
- `crates/aratu-android/tests/apps/PicturesTest.java`, `crates/aratu-metal/tests/pictures.m`
