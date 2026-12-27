# ADR-0045: Each finger by itself, two as a pinch, and an element that enlarges

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.1

---

## Context

The host followed one pointer. A second finger on a phone was the first one jumping, two buttons
could not be held at once, and nothing could be enlarged with two fingers: no photo, map or document
viewer. Both platforms have recognizers for pinches (`UIPinchGestureRecognizer`,
`ScaleGestureDetector`), but they know nothing of Aratu's elements, of what a finger already holds
or of a list that scrolls around them.

Two things made an enlarged element look worse than native: its images were made for its box and
stretched, and an element that turned, grew or slid had everything inside it in the scene wherever
it was (ADR-0040), so a gallery of photos that can be enlarged decoded all of them.

## Decision

**Each finger by itself.** The shells tell pointers apart by the number the system gives them
(`Pointer::Touch`). The host keeps, for each finger that is down, what it will tap, press and hold,
and what follows it. What one finger has, the next leaves alone: two fingers press a button each,
and a list scrolled by one is not taken by another.

**Two fingers as a pinch.** Two fingers over an element with `on_pinch` pinch it: the innermost one
under both, unless one of them already moves something around it. It begins once they go 10 points
apart or together, turn as far at their distance, or their middle moves 15 points. Then what they
pressed lets go, what they panned is released with no speed, nothing is tapped, and the finger that
is left when the other lifts goes on by itself. `Pinch` says where the middle was in the element,
how far it went, how many times as far apart the fingers are, how far they turned and how fast the
middle moved when they let go, in the coordinates the element is moved in. Both fingers of one event
are taken as one move: a move within 2 ms of the pinch's start resets where it starts.

**A trackpad pinches too.** AppKit's magnify and rotate go to the element under the cursor
that takes a pinch, as two fingers 100 points apart would, with nothing pressed.

**`zoomable(most)` enlarges an element as a photo.** Two fingers enlarge it about their middle, up
to `most` times, with resistance past it and below its size (the excess to the power 0.35), and it
springs back (2.5 Hz, critically damped) to where it leaves no gap at its edges. One finger moves it
while it is enlarged, pulled past its edges by less and less, and throws it 0.2 s of its speed;
while it is not, the finger goes to what scrolls around it. Two taps enlarge it 2.5 times about the
point, and back.

**What turns, grows or slides is in the scene whole or not at all**: all of it while a box three
times its own, moved as far as it ever went, is near sight, and none of it otherwise.

**Images are made finer for an element at rest grown.** Once the scale a pane shows at has stayed
for 120 ms, and nothing told to the scene is on its way, its images are made again for that size: in
steps of √2, no larger than the image and no side past 4,096 pixels (ADR-0046). The stretched
picture stays until the finer one is ready.

**Texts too, since version 1.1.** When a pane's images are made again, its texts are drawn again
with as many pixels to the point as the images have, up to 256 pixels to the em: past it a glyph
takes more of the atlas than its sharpness is worth, and Skia draws such glyphs as paths. A text
that changes in a pane drawn finer is drawn as fine.

**Motion told to the scene ends at rest.** A pane on a track (ADR-0034) is noted grown as its track
ends, when the motion is told, and what it shows is made for that size once the motion is over.

## Alternatives Considered

- **The platforms' recognizers.** Two implementations with their own thresholds, which would have to
  be told which element is where and which finger a list already took.
- **A gesture arena**, as in Flutter. More general; asking from the inside out, and keeping what a
  finger holds, settles the cases so far (ADR-0032).
- **Two made-up fingers for a trackpad**, as Android does for touchpads. Whatever is under the
  cursor would show itself pressed before the pinch began.
- **Making images finer at every frame of a pinch.** A decode for each step; at rest they are made
  once.
- **Making them finer while the element still springs**, as soon as the scale it rests at is known.
  On Android the drawing thread would upload a photo of 12 megapixels, 48 MB, in the middle of the
  motion.
- **Text at most four times as fine as its box**, whatever its size. A clock of 100 points with
  three pixels to the point would put glyphs of 1,200 pixels in the atlas.
- **Large glyphs as paths**, as Skia. Sharp at any size, but a second way to draw text.
- **Tiles**, as `CATiledLayer` and the Photos app. Memory bounded at any size; much more work, while
  one image of up to 4,096 pixels a side holds a photo of 12 megapixels whole.
- **Lighting everything inside an element that grows**, as before: two hundred photos in a gallery
  were two hundred decodes.

## Consequences

`examples/photo` shows a chart the app draws, or a photo. Enlarged and back on every frame on a
MacBook M4 (macOS 26.6.2, `--release`, `--auto --frames 480`, three runs): 78 to 104 µs of main
thread a frame p50, of which 18 to 20 to update, no bytes uploaded, 116 to 119 frames a second.

Films of pinches, drags, turns and two taps had no frame unlike both of its neighbours: none of 112
on the Android 17 emulator and none of 404 on the iOS 27.0 simulator. A photo of fine print, 12
megapixels, enlarged three times on the emulator, by the mean of an edge filter over the middle of
the screen: 51.7 at its size, 36 to 40 stretched, 51.5 once made finer, with the light of the middle
between 201 and 204 all along. It became finer 1.9 s after the fingers lifted: the spring, then 120
ms, the decode and the upload. On the simulator the light stayed between 199.8 and 202. Enlarged six
times it is no finer, as the photo has 4,032 pixels.

A gallery of 200 photos that can be enlarged has 2 to 5 pictures in the scene as it scrolls. The
random screens (`random_tests.rs`) have elements grown 2.5 times, and 1,200 seeds of 40 rounds
looked as if mounted anew.

Since version 1.1 `examples/photo` names the chart over its middle, and on Android shows the chart
before the photos. On the Android 17 emulator the names were as sharp three times as large after a
pinch and after two taps, and back at their size the screen was the same to the pixel as before
it was enlarged (none of 1,566,000 pixels differed). Drawing again 40 lines of 17 points with three
pixels to the point took 1.77 ms at twice the size and 3.33 ms at four times on the MacBook M4, the
first time (`time_drawing_a_grown_screen_of_text_anew`), and 0.45 ms (median of 10) back at a size
whose glyphs the atlas kept.

Before version 1.1 a pane grown by motion told to the scene kept the detail it had before: its
growth was noted only by frames that placed it, and none did at its end, so after two taps its
images and texts stayed as they were. With texts drawn finer, two taps back left their glyphs
shrunk: 4,847 pixels of the names differed from the screen before.

A photo of 12 megapixels enlarged is 48.8 MB, and as much again in the backend. Glyphs are drawn
again on the main thread, in the frame that finds the pane at rest. A trackpad's two-finger scroll
does not move an enlarged element; a drag does. Each Android event moves the fingers one input at a
time, all before the frame.

## Prior Art

- [Gesture disambiguation](https://docs.flutter.dev/ui/interactivity/gestures#gesture-disambiguation)
  in Flutter: recognizers that meet in an arena. It is one of the alternatives above.

## References

- [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md), [ADR-0021](adr-0021-spring-motion.md),
  [ADR-0025](adr-0025-images-as-pictures-with-a-texture-each.md),
  [ADR-0028](adr-0028-scale-and-rotation-as-a-layer-transform.md),
  [ADR-0032](adr-0032-screens-stacked-by-one-position.md),
  [ADR-0040](adr-0040-only-what-is-near-sight-is-in-the-scene.md),
  [ADR-0046](adr-0046-images-read-as-the-system-reads-them.md)
- `crates/aratu-ui/src/host/gestures.rs`, `crates/aratu-ui/src/host/pinches.rs`,
  `crates/aratu-ui/src/zoom.rs`, `crates/aratu-ui/src/host/detail.rs`,
  `crates/aratu-ui/src/host/light.rs`, `crates/aratu-ui/src/host/baking.rs`,
  `crates/aratu-ui/src/finger_tests.rs`, `crates/aratu-ui/src/text_tests.rs`,
  `crates/aratu-ui/src/baking_tests.rs`, `examples/photo`
