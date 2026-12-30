# ADR-0012: Scrolling as a Layer Offset

**Status:** Accepted
**Date:** 2026-12-20, amended 2026-12-30
**Version:** 1.15

---

## Context

**Current Situation:**
`aratu-ui` put every node of a screen in one scene layer. Content taller than the view ran past its
edge (`tiles` on a phone), and nothing could scroll.

**Problem:**
A scrolling list is the scenario mobile toolkits are compared on. Moving the rows one by one costs
in proportion to the list, on every frame of the gesture.

**Requirements:**

- A frame of scrolling costs the same whatever the number of rows
- Rows are cut at the box they scroll in, on every backend
- What comes after the scrolling element in the tree paints above its content
- A touch scrolls with the feel of the platform: a tap is still a tap, a release coasts

---

## Decision

**A scroll element's children live in scene layers of their own**, and scrolling sets those
layers' offset. The nodes keep the rectangles layout gave them.

- **`Layer::clip`** (`aratu-scene`): a rectangle of the view the layer may paint in, which its
  offset does not move. Hit testing stops at it. Metal and wgpu apply it as a scissor rectangle
  (`Viewport::scissor`); the compositor path as a parent `CALayer` that masks to its bounds. Two
  conformance cases cover it on the four stages.
- **Panes** (`aratu-ui`): the screen is one pane and each `scroll()` opens another for its
  children. A pane owns its scene layers in paint order. When a nested pane closes, what paints
  next in the outer one goes into a new layer, so tree order stays paint order.
- **After layout**, each pane's layers get the pane's box as clip and its accumulated scroll as
  offset, rounded to the physical pixel. A nested pane's clip is cut by the outer one's.
- **The content's height** is read from the direct children's boxes, only for a pane whose element
  layout visited. taffy's `content_size` feature would compute it for every node.
- **Input**: a wheel or trackpad scroll moves the innermost pane under the pointer that has
  somewhere to go. A touch scrolls once it has travelled 10 points, and stops being a tap. Released
  moving, the content coasts: its speed, measured over the last 100 ms, decays at UIKit's rate
  (0.998 per millisecond). A touch stops it; so does the end of the content. The way is told to the
  scene when the finger lets go (ADR-0036).
- **`position(signal)`** ties a pane's position to a signal in both directions.

Measured on `examples/list` (MacBook M4, `--release`, 120 Hz, `--auto` scrolling 12 points per
frame, 600 frames, 3 runs, Metal path):

| Rows  | Main-thread work p50 | p99        | Uploaded per frame |
| ----- | -------------------: | ---------: | -----------------: |
| 200   | 111 to 151 µs        | 229 to 323 µs | 32 bytes        |
| 2,000 | 143 to 165 µs        | 281 to 292 µs | 32 bytes        |

The 32 bytes are the one layer uniform.

### Scroll indicators (version 1.5)

`scroll_indicator(color)` adds one decorative layer above the pane's content. Later mounts go
below it. The thumb uses the visible fraction of the track, with an 18-point minimum limited
by available space. Its layer moves along the trailing edge with the same clip and opacity as
the pane. Hit testing skips that layer. A pane with no overflow gives the thumb an empty rect.
The extra layer and quad exist only on request. The thumb cannot be dragged.

Since version 1.9 it is there while the content moves, as on both phones: it goes 300 ms after that
rests, in 250 ms, and shows for 1.2 s when there first is something to scroll. The app wakes once,
to send the thumb's layer along a track of two places (ADR-0034). A glide told ahead (ADR-0036)
takes the thumb along in sight. One that went stays away while its screen slides.

### Pages (version 1.10)

`paged()` has a scroll element rest a box at a time, as `isPagingEnabled` and Android's
`PagerSnapHelper` do. The finger lets go where it is; a throw of 300 points a second or more goes
on to the next box in its way, a slower release to the nearest, never two boxes. The way there is
critically damped at 25 radians a second, some 0.35 s, and no faster than it gets there without
passing it. It is a way of the coasting, so it is told to the scene as a throw is (ADR-0036): a
test finds frames on the way that was told, never past the page, and the last one on it.

Since version 1.13 the page in sight stays there when the element takes another size, as when a
phone turns, for its pages take that size too. Its offset stayed in points before, between two of
them. Content that did not grow with the element goes back to the start of the page that it is in.

### Cards on a shelf (version 1.15)

`snap_every(step)` stops at multiples of a length that the app gives, for cards that are narrower than the shelf: the
width of one and the gap after it. It counts from where the content rests at its start, so with the same
`content_insets` on both sides each card stops in the middle. The end of the content is a stop as well.

A throw goes to the stop that is nearest to where it would rest at the `fast` rate of a `UIScrollView`, a tenth of its
speed a second away, and one on at least. At the usual rate it went five times as far, past cards that nobody could
see. The way there is that of the pages. The step may follow a signal, as the width of the window, and the card in
sight stays there as the phone turns.

A screen reader goes as many cards on as were seen whole, and a whole page where there are pages. It went 85% of the
view before, and rested between two of them.

### To a place that the app names (version 1.14)

`scroll_to(position, to)` goes to an offset along the way of a page, so fast at first, some 0.45 s
for two screens, and never past it. `position.set` is there at once, as before. The element is found
by the signal, as for `fling`. If none has it yet the signal is set, and the element opens there.

The place is worked out anew in each step: the end is farther once rows were measured, or came along
with the call, for which the first step waits. Of a way of more than two screens only the last two
are gone, for each row on it would be made for one frame. Compose does the same in
`animateScrollToItem`. In a list of 100,000 rows the way to its end makes no more than four screens
of them.

A tap on the status bar of an iPhone goes to the start, as in each app of the system. UIKit tells it
to a `UIScrollView` and to nobody else, and only if just one in the window asks for it. So there is
an empty one that is never at its top. What scrolls is the largest element in sight that goes down,
by what a screen reader has of the screen, or the native view in the middle of it, such as a web
page. A second tap on a tab of a `tab_view` does the same, once the stack in the tab is at its first
screen: the tap before that leads there.

### Where a finger finds it, and pulls (version 1.11)

A hit test of the scene finds boxes, and a scroll element draws none. It is touched wherever it is
seen all the same, unless a box is drawn over it: by drags, taps, pinches and the wheel. Until this
version a finger between two texts of a list found the card behind the list. The page scrolled in
its place, and a shelf stayed where it was.

`pull(signal)` tells how far a finger holds the content past its start, in points, resisted as on
iOS. The content goes along where the elastic effect is on, and stays in its place elsewhere, as
under Android's `SwipeRefreshLayout`. What can be pulled keeps such a drag from a sheet or a page
around it, also if its content all fits. A throw that comes to the start is not a pull, nor is the
wheel; a page back asked by VoiceOver at the start is one. `refreshable`, in `aratu-components`, is
made of this signal.

### Content under a header and a tab bar (version 1.12)

`content_insets(insets)` has the content rest that far inside of the edges it scrolls to, and go on
under what covers them, as `contentInset` does in UIKit and `clipToPadding` in Android. The position
is still the point of the content that is at the edge of the element, so it starts at less than
zero, by the first inset, and ends past the last of the content by the other. Both ends are one
`Travel` in the pane, and all that asks how far it goes asks that: fingers, the elastic effect,
throws, pages, the thumb, the signals near an end, a screen reader, content that sticks to its end,
and headers, which stay right under the bar.

Padding looks the same at rest, and is part of the layout: a header that gets smaller as the page
scrolls would lay the page out and place all of it in each frame. A change of the insets places no
node. It moves the content only if that was at its start, or past an end.

A position of zero that the app gives as the element opens is the start, since that is what a new
signal has. Later zero is zero, under the header.

### One axis per pane (version 1.4)

`horizontal_scroll()` lays out a row and clips its children to its box. Its position signal,
wheel motion and touch velocity are in horizontal points. A vertical `scroll()` can contain a
horizontal strip. Each wheel event uses its dominant component. A touch chooses an axis on
crossing the tap threshold and keeps it until release. Ties select the vertical axis.
Start with the innermost scrollable pane and follow its ancestors to find the matching axis.
A new touch interrupts coasting on that chain. Reaching an edge does not hand the drag to a
different pane. No second axis or independent physics loop is needed on a pane.

### Elastic touch scrolling (version 1.6)

On iOS, a touch can pull the scroll layer beyond the content bounds. `overscroll(bool)` enables
or disables this on a pane. Resistance increases as the distance grows. Releasing a pull or
flinging into an edge returns the layer to the boundary with a critically damped spring.
The logical position, row window and indicator remain within the content bounds. Wheel
input and a programmatic jump clear the transient displacement. The returning layer uses
the existing frame loop and needs no new layout, view or draw call.

This applies to scroll panes with scrollable content. The resistance and spring frequency are
framework parameters.

### Android fling trajectory (version 1.7)

After a drag release on Android, calculate duration and distance from the AOSP
`OverScroller` spline at default friction. The velocity and resistance both scale with
pixel density, so Aratu can work directly in logical points. Sample the trajectory with
a table generated at compile time and advance by the displacement since the previous frame.
This lets a measured list correct its anchor without resetting the fling's timing.

Input still goes through Aratu's gesture router and velocity estimator. The spline runs
inside the existing scroll bounds. The Android glow and stretch effects are outside this
implementation. On each platform the first frame after release advances by at most the time
since release, so an idle interval cannot consume the fling or edge return.

### The virtualized list (version 1.1)

`list(count, row_height, row)` is a scroll element that mounts only the rows near its box, two
beyond each end. The count can be fixed or read from signals (ADR-0019).

- **`row` is built from a signal of the index it shows.** A row that scrolls out is given the
  index that scrolled in by writing that signal: its text and colors follow through their own
  bindings, and nothing is mounted or unmounted while scrolling.
- **Rows hang from a spacer** as tall as all of them, so the list scrolls as far as if they
  were mounted. Each row sits at the spacer's top in layout, and a per-node lift puts it at its
  index: moving a row is placing its subtree again, with no layout pass.
- **The host's nodes link to their children** instead of spanning a pre-order range, so rows can
  be mounted after the screen is, when the box grows.
- **Scroll positions are `f64`**, and a list's rectangles are relative to a base that follows
  it, moved when the list is 65,536 points away from it. `f32` rectangles 20 million points down
  would be exact to 2 points; with the base they stay exact
  (`rows_stay_exact_twenty_million_points_down`).

Against an `NSTableView` that reuses its row views (`docs/benchmarks/2026-12-20-macos-list.md`,
600 frames, median of 3 runs, Aratu / AppKit):

| Case                               | Process CPU   | Main-thread work p50 | Peak memory |
| ---------------------------------- | ------------: | -------------------: | ----------: |
| 1,000 rows, 12 points per frame    | 0.32 / 1.21 s | 118 / 1,657 µs       | 19 / 18 MB  |
| 100,000 rows, 12 points per frame  | 0.33 / 1.24 s | 119 / 1,720 µs       | 19 / 18 MB  |
| 1,000 rows, 60 points per frame    | 0.43 / 1.52 s | 354 / 2,283 µs       | 19 / 19 MB  |
| 100,000 rows, 60 points per frame  | 0.41 / 1.53 s | 342 / 2,304 µs       | 19 / 19 MB  |

So few nodes are mounted that the adaptive backend keeps the list on compositor layers. Of a
frame's work the UI's share is 1.3 to 1.9 µs at 12 points per frame, and 6.7 to 7.0 µs when every
frame recycles a row (`time_list_scrolling`, with no renderer).

### Moving any subtree (version 1.2)

`offset(by)` gives an element a pane of its own that neither scrolls nor clips: the element and
everything in it paint there, and `by` is added to the pane's layer offset. A frame that changes
it places no node and uploads one uniform, or sets one layer position on the compositor path.
`animate(signal, to, seconds)` drives a signal one step per frame, easing out, and the shell
keeps drawing while an animation runs.

With the header of `examples/list` sliding 120 points over a second, the 100 frames of one run
took 32 µs of main-thread work at the median and uploaded nothing.

`opacity(value)` works the same way: a layer has an opacity next to its offset, in the same
uniform, and a pane's is multiplied down the panes inside it. On the compositor path it is the
group's own opacity. On the GPU paths each quad and glyph is faded by itself, so where two of
them overlap inside a fading element the one below shows through; a group fade there needs an
offscreen pass, which nothing has asked for yet.

---

## Alternatives Considered

1. **Move every row's rectangle**: a write per node per frame, and the dirty pages uploaded with
   them. It is the cost the requirement rules out.
2. **A native `UIScrollView` driving the offset**: the platform's physics for free, but one more
   view per scroll element, a different mechanism per platform and nothing on macOS or Android.
   The decay rate is the one number taken from it.
3. **A stencil or an offscreen pass for the clip**: needed for rounded or rotated clips, which
   nothing asks for yet. A scissor is free.

---

## Consequences

### Positive

- A frame of scrolling writes one uniform, or one layer position on the compositor path, and
  places no node: 2,000 rows scroll at the cost of 200
- Taps land on what is under the finger after scrolling, with no extra bookkeeping: hit testing
  reads the same offset the renderer draws with

### Negative

- **A `scroll` element mounts, lays out and draws every child**, visible or not. Mounting all of
  2,000 rows took 0.56 s of process CPU and 150 MB where the `list` took 0.33 s and 18 MB.
  - **Mitigation:** `list`, for rows of one height.
- Virtualized lists are vertical. `variable_list` accepts supplied heights (ADR-0020), and
  `measured_list` learns heights during layout (ADR-0022).
- **Each pane adds scene layers**: two draw calls per layer on the GPU paths.
- **One touch at a time**: a second finger is ignored (ADR-0011).
- A `UIScrollView` that the app mounts itself has to have `scrollsToTop` off. With two that ask for
  it, UIKit tells neither of a tap on the status bar.

### Neutral

- A scroll element shrinks to the room its parent has; its automatic minimum size is zero.

---

## Prior Art

- [`OverScroller`](https://android.googlesource.com/platform/frameworks/base/+/refs/heads/main/core/java/android/widget/OverScroller.java)
  of Android: the curve by which a list slows down there.
- [ScrollMechanics](https://github.com/super-ultra/ScrollMechanics): the elastic edge of a scroll
  view of iOS as a formula, with a resistance of 0.55.
- [Inside look at modern web browser, part 4](https://developer.chrome.com/blog/inside-browser-part4),
  by Mariko Kosaka: a page that scrolls by layers that are rasterized already, with no work of the
  page.
- [`RecyclerView`](https://developer.android.com/develop/ui/views/layout/recyclerview) of Android: a
  list that makes only the rows it needs, and shows another item in the one that scrolled away.
- [`snapToInterval`](https://reactnative.dev/docs/scrollview#snaptointerval) of React Native: stops at multiples of a
  length, "typically used" with the fast rate.

---

## References

- ADR-0002, ADR-0008, ADR-0010, ADR-0011, ADR-0019, ADR-0020, ADR-0021, ADR-0022
- `crates/aratu-ui/src/host.rs` (`Pane`), `crates/aratu-scene/src/layer.rs` (`Layer::clip`)
- `examples/list`
