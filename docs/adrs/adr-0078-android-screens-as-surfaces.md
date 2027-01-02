# ADR-0078: Android screens as surfaces that the system moves

**Status:** Accepted
**Date:** 2026-12-23, amended 2026-12-31
**Version:** 1.14

---

## Context

On Android each frame was drawn with Vulkan, also when a list only moved (ADR-0039). For an inbox
thrown at 120 Hz that is 38 ms of processor time a second, a swapchain of three images of 10 MB, and
a driver that no small app would load otherwise: the smallest one took 17.2 MB of PSS against 15.8
for the same app in Views, the last measure where Aratu was behind.

On Apple systems a scene is shown by layers of Core Animation, which move and fade with nothing
drawn (ADR-0009). Android has the same thing in its compositor, SurfaceFlinger. An app reaches it
with `ASurfaceControl`: surfaces inside of surfaces, each with a buffer or a color, whose changes go
out together in a transaction. What was missing was a way to draw into those buffers without a GPU,
which `aratu-raster` is (ADR-0077).

## Decision

**A scene is a stack of groups, and a group is a grid of tiles** (`aratu-surfaces`). The layers of a
scene that stay where they are go together. One that moves, scrolls or fades leads a group of its
own, with the layers that move along with it. Each group is a surface with a position, a crop and an
opacity, so a frame in which a group only moves draws nothing. The opacity goes in steps of 1/255
(version 1.10): a screen with 8 bits a channel cannot show finer ones, and each cost a transaction.

A tile is as wide as the window and a quarter as tall. It is nothing, one color in a part of it,
which takes no memory, or a buffer around what is painted in it. The color behind the whole scene is
a surface of its own, so that a group looks the same wherever it goes.

**What changed is drawn again, and no more.** The copy of the scene tells what each slot had and has
(ADR-0077), so a tile draws the part of it that looks different. A box that has another size looks
different near the edges that moved, as far as its corners, its border or its blur go (version 1.4).
The system reads a buffer for one or two frames after another took its place, so up to four take
turns in a tile that changes in every frame, and each one knows what it lacks.

**What grows gets room to grow** (version 1.4). A buffer has sides of whole steps of 64 pixels, and
a new one costs a call to another process. Once what a tile shows outgrows its buffer, the next one
is up to twice as large, on the sides that grow. Those that are left over are kept until the app
rests, up to the pixels of a whole window, and a tile takes one that is up to twice as large as it
needs.

**A finger that goes down has buffers made for a whole window** (version 1.4). It often opens
another page or scrolls to other rows, and a new page would ask for all of its buffers in its first
frame. They are made one by one between the frames of the touch, and freed a second later if nothing
took them.

**A layer gets its own surface when that saves drawing.** One that covers a sixteenth of the window
gets it at its first step, a smaller one at its second. One whose content is drawn again anyway does
not: the layout moves a text field that way, with its text, box and clip.

**What a scroll view takes along is one group** (version 1.5). The scene tells for each layer which
scroll view moves it, by the lowest layer of its content, as long as there is more of it than shows.
The group has the place and the clip of the scroll view, so it stays the same while rows come and
go, and rows with layers of their own are drawn before they are in sight. One that moves on its own,
as a row that a finger takes aside, leaves it.

**What an app moves by itself scrolls if it is longer than its clip** (version 1.9), as the tiles of a
map do. What is shorter and only cut by the clip, as a pin at the edge, goes on with the layers that
move as it does. Each row of a hundred pins had a group of its own once its first one touched the edge,
and all were drawn again as that one left.

**A page is drawn once as it opens** (version 1.1). A layer on a track is known to move before it
does, so its group is there from the first frame. Its content is drawn for the pixels it comes to
rest at, and is the same when the group goes back into another. Groups that part or join take over
the tiles that save the most drawing, and what an opaque layer covers is not drawn again. All that
is new in a frame goes to several threads together (ADR-0077).

**Layers go together if they do so to the end** (version 1.2). Springs set off and settle so slowly
that their steps look alike whatever the way is, and sixty cards joined and parted at both ends of a
shuffle. So the next frame, the one 100 ms later and the end of the way have to agree. A layer that
led a group leads until the app rests, and past 100 groups the rest is drawn in the ones there are.

**What is gone needs no group** (version 1.13). A stack hides the page that another one covers with the last step
of its slide. That end made the page see-through, and layers do not ride with what is see-through, as they would
show through each other. So each button and label of the page had a group of its own as the slide began. Now an
end that is not seen does not count, and layers that are both gone by then are said to go together. The
track holds the page as it is until it is gone, and does not pass through half of its opacity, which was
see-through again for one step of 8 ms.

**What looks as before waits for the next frame** (version 1.14). A second after the last frame the groups of what no
longer moves come back together. Often nothing is drawn for that: a surface leaves, and others are ordered anew.
SurfaceFlinger still made a frame of it, and that one took 21 ms of processor time after each page that opened or
closed, where one of the slide takes 3 (emulator of Android 17). The change stays in the transaction now, and goes with
the next frame that has something to show, unless something was drawn for it or it gives memory back.

**The compositor scales, too** (version 1.2). A layer that a track takes to another size, as a card
that comes or a button that is pressed, is drawn once, in the larger of the two, and shown smaller,
with its edges on whole pixels all the way. Back in its own size, or at rest in another, it is drawn
in that.

**It scales what the app scales, too** (version 1.8), as a page that shrinks with a finger or a
photo between two. Its end is not known, so it is shown as it was drawn until it is 15% larger than
that, or half as large, and is then drawn for the size it has. What gets smaller and has more to
show, as a photo that is let out again, is drawn 15% smaller than it is, with what comes in sight
until it gets there. So each time it takes one window. The first step may be the only one: from 3%
on it is drawn for its size at once. Once the app stopped for 100 ms all of it is drawn as it is.

**Another thread draws the tiles that are about to come in sight** (version 1.6), and what changed
out of sight in one that shows. It is lent one tile at a time, with a snapshot of the scene that
shares what is in the layers until it changes. It makes the buffer, draws in it and gives it back to
the system, which took up to 38 ms of the thread that shows the frames. A frame waits for a tile
that is lent only if it is in sight by then. One tile past each edge of the window is kept drawn.

**Rows are there as far as tiles are drawn** (version 1.6). A list had two rows past the window, so
a tile was drawn in pieces, as its rows came, and one behind again as they left. The shell tells the
app how far that is, half a window, and lists and texts go as far. The frame that opens a scroll
view does without, and rows come four at a time in the frames after it.

**At rest there is less.** After a second without a frame the layers that stopped go back together,
and every buffer that is not on the screen is freed, except one where the last change was. A clock
that ticks each second needs it. After a frame that drew much, the memory that the allocator keeps
goes back to the system once there is a pause of 100 ms (version 1.2).

**A tile with nothing in the crop of its group is hidden.** SurfaceFlinger shows all of a surface
whose crop does not meet the one of its parent, also the pixels that nobody drew: a row that closed
over its text showed what its memory held before. The compositor of the tests does the same, and no
random scene may ask for it.

**The keyboard and the screen go in the same pass** (ADR-0044). The transaction with the frame is
applied right before the keyboard is moved. There is no queue of images between them anymore.

**Vulkan is there for what is too much to draw.** It starts on a thread of its own, beside the
surfaces, when four frames in a row took 4 ms or more to draw, when there is a native view, whose
hole is cut by a shader, and when the system reads the pixels of the window, as its loupe does. The
time to get buffers does not count, and a frame that draws in a new one, which has to be all of it,
counts for a quarter (version 1.3): an app that opens had Vulkan started for an animation that takes
0.2 ms a frame once each buffer was drawn. What the other thread draws ahead counts on its own:
Vulkan starts when six tiles, one after the other, took more than a sixteenth of the time since the
one before (version 1.7). Vulkan takes about as much of the processor for as many frames, and a page
that opens has fewer tiles ahead. A list that is thrown goes to Vulkan in a third of a second where
a tile takes 6 ms, and stays with the surfaces where it takes 3.

The thread that starts Vulkan also draws its first frame in the window, under the surfaces, as the
GPU takes long for it (version 1.6). By the time it takes over it has the scene of a copy, and gets
only what is other since. The surfaces go once its frame is ready. After two seconds of calm they
cover the window again and Vulkan goes away with its memory. A screen that needs it again within 20
seconds keeps it for twice as long, up to a minute.

**The window has a blank buffer.** Without one it gets no touches and no screen reader sees it. A
smaller one scales the surfaces over it. So it is as large as the window, in the format with the
fewest bytes, and nothing is written in it. It comes after the first frame, which does not need it.

**The first frame is drawn before there is a window** (version 1.1, ADR-0033). Drawing needs buffers
only. The surfaces are made when the window comes, which is all that is left to do by then.

`Backend::Vulkan` draws everything with Vulkan, and `Backend::Layers` nothing. Before Android 13 Vulkan
draws everything too: on 11 a surface cannot be placed inside of another, and on 12 none goes in a window.

**On Android 13 and 14 the surfaces go in one that Java puts in the window** (version 1.12). Since 12 the
surface of a window comes from a queue in the app, which the compositor does not know, and until 15
`ASurfaceControl_createFromWindow` returns nothing for it. But a window has a root, and since 13
`AttachedSurfaceControl` puts a surface of the app in that. `SurfaceParent` has one, and ours are inside of it.

**No error of the surfaces ends an app** (version 1.11). Vulkan takes over from them, and keeps the screen. It
used to hand the screen back after two seconds of calm also where a window takes no surfaces, and so **each app
closed** at the next touch on Android 12 to 14.

## Alternatives Considered

- **The processor draws the whole window in each frame**, through `ANativeWindow_lock`. 2.1 to 2.6
  ms a frame on the emulator, and as much power for a list that moves as for one that changes.
- **A `SurfaceView` or a `TextureView` for each layer.** Java objects for what a native call does,
  and they bring the renderer of views that the activity does without (ADR-0030).
- **Tiles drawn with Vulkan**, as Chrome does with OpenGL. They would be quick on any phone, but a
  small app would load the driver again, and a tile would wait for the GPU.
- **Vulkan always ready, freed at rest.** It has to start for the first frame, which is when a small
  app is measured, and when it is waited for.
- **Tiles that show as they are ready**, blank until then, as in a browser. No frame would wait for
  one, and a quick throw would show holes.
- **Finding the scroll views from the clips and from what moves together**, as before version 1.5.
  At rest a list looks like the page under it, a button over a list like a row, and a row that
  touches the edge of the list like something that scrolls. Each of those was drawn again once the
  list moved.
- **A surface of its own for each layer.** A page with twenty small layers would have the compositor
  put twenty surfaces together in each frame. Phones have planes for a few.
- **No buffer in the window, or one of a pixel.** No touches, or surfaces a thousand times too
  large.
- **A `SurfaceView` as the parent on Android 12**, which has no other way. It is there only after the first layout of
  the views, and the first frame would wait for it. It was not tried.

## Consequences

Android 17 emulator on a MacBook M4, 120 Hz, `ship`. The inbox of `examples/mail` thrown for 5 s,
`python3 bench/android/run.py --reps 7 --seconds 5`, medians; Vulkan was measured apart, beside the
surfaces of an hour before, with 3 repetitions:

| | Surfaces | Vulkan | Views |
| --- | ---: | ---: | ---: |
| Processor time of the app, ms a second | 14 | 38 | 69 |
| Of the compositor, ms a second | 46 | 63 | 32 |
| Frames a second | 43.7 | 44.6 | 23.6 |
| Memory, PSS, MB | 16.1 | 17.9 | 16.4 |

- **A frame that moves things takes 10 to 60 µs to work out and 60 to 200 to send.** One that the
  keyboard pushes, in `examples/form`, draws the two fields in 0.7 to 2 ms.
- **The keyboard:** in the compositor's own trace, 196 of 196 passes had it and the content at the
  same pixel, 8.3 ms apart. So did 503 of 503 with 120 taps at random, some mid-way. With Vulkan a
  slide had about 12 passes there, and now it has 33.
- **A list whose rows have layers of their own**, `list-scroll L` of xplat-benchmarks, thrown 5
  times down and 5 up at 60 Hz, counted in memory: 2 groups instead of up to 19, no frame that draws
  instead of 198 of 290, and 10 µs instead of 46 to work out a frame (medians, on a Mac M4).
- **The same list thrown without a pause**, 5,000 points a second every 0.55 s, at 60 Hz: 56 frames
  a second and 5 missed, with 86 ms of processor time a second, from 43, 17 and 268 before version
  1.5 (medians of 4 times 5 s, taking turns). It goes to Vulkan in the first second. Vulkan alone
  shows 54, misses 7 and takes 59. The memory goes from 18 to 32 MB: the driver of the emulator
  keeps 4 for each thread that used it. The inbox stays with the surfaces, at 7 ms a second and 15.5
  MB.
- **The list of xplat-benchmarks thrown by a finger**, five times up and five down, medians of 3
  turns: 55 frames a second and 6 missed, with 84 ms of processor time a second. Views show 38 and
  miss 15 with 475, Compose 39 and 11 with 465, NitroUI 39 and 12 with 437. Until version 1.7 Aratu
  missed 7 to 8, as it stayed with the surfaces for most of a second.
- **Going to Vulkan** holds the thread that draws for 25 to 52 ms on the emulator, from 26 to 80
  before version 1.6 (5 traces of each). Its GPU tells about a frame later that one is ready.
- **A page that opens or closes** draws 3.0 million pixels in one frame, a window and a sixth.
  Before version 1.1 it drew 13.5 to 15.8 million in six frames or more.
- **Sixty shuffled cards**, `--suite cards` of the same script, 5 repetitions: 20 ms of processor
  time a second, 125 in the compositor and 17.5 MB, from 59, 65 and 31.3 when the screen went to
  Vulkan for them. Of 521 frames, 7 draw something. Views take 42, 28 and 17.3 for a third of the
  frames.
- **A sheet that a finger drags up**, from 1,050 to 2,100 pixels in 0.7 s: 20 new buffers instead of
  55, and 2 frames of more than 4 ms instead of 8 (medians of 4 drags of each, interleaved).
- **A page that shrinks with a finger** to 88% in 30 frames, with corners that grow to 18 points:
  2.5 windows drawn in all, from 19.6 before version 1.8, and none without the corners, from 26.3.
  One of 200 boxes that two fingers zoom to three times its size and back: 7 windows in 30 frames,
  from 30 (counted in memory).
- **The first frame of a page** that a tap of 80 ms opens or closes takes 6 ms, from 9 when its
  buffers were made in it (medians of 6, one build after the other).
- **There are two ways to draw on Android.** 2,000 random scenes and 1,200 random uses of an app
  look the same through surfaces as drawn whole, to 3 levels of 255, and the conformance tests hold
  both ways to the same pixels. What the compositor scales is compared once it has its own size
  again.
- **The loupe comes about 100 ms after the selection** on the emulator, where Vulkan has to start
  for it.
- **An app that needed Vulkan once keeps some of its memory:** 7 MB on the emulator, in the driver.
- **On the emulator of Android 14** the same inbox takes 10 ms of processor time a second with surfaces and 54 with
  Vulkan, 19.5 and 26.0 MB, and is there after 275 and 445 ms (medians of 5, taking turns). On 11 and 12 an app takes
  what Vulkan does.
- **The compositor has more surfaces to put together.** A phone with too few planes for them uses
  the GPU for it. No phone was at hand to measure that. A whole window takes the slow cores of an M4
  0.6 to 2.8 ms to draw (ADR-0077), which is the nearest we have to a cheap phone.
- The blank buffer takes 5.2 MB of graphics memory on a window of 1080 by 2424, and a tile 2.8. A
  swapchain takes 31.

## Prior Art

- [How cc works](https://chromium.googlesource.com/chromium/src/+/HEAD/docs/how_cc_works.md): the
  layers of a page as tiles, each with a content of its own.

## References

- [ADR-0009](adr-0009-presenting-through-compositor-layers.md),
  [ADR-0030](adr-0030-an-activity-of-our-own-on-android.md),
  [ADR-0033](adr-0033-an-android-shell-of-our-own.md),
  [ADR-0039](adr-0039-vulkan-by-hand-on-android.md),
  [ADR-0044](adr-0044-the-screen-and-the-keyboard-together.md),
  [ADR-0077](adr-0077-a-scene-drawn-by-the-processor.md),
  [ADR-0080](adr-0080-layout-in-whole-pixels.md)
- `crates/aratu-surfaces`, `crates/aratu-android/src/{surfaces,buffers}.rs`,
  `crates/aratu-shell/src/android/painter/`
- `docs/benchmarks/2026-12-21-android-inbox.md`
