# ADR-0044: The screen and the keyboard go together

**Status:** Accepted
**Date:** 2026-12-21, amended 2026-12-25, 2026-12-27, 2026-12-28 and 2026-12-31
**Version:** 2.6, a way back while the keyboard comes

---

## Context

Content padded by `safe_area()` rises above the keyboard, and followed it as it slid by a layout per
frame for where the keyboard was when the frame began (ADR-0026, ADR-0030). It was always late. The
keyboard is another process's window or layer, moved by the system while the frame is laid out,
drawn, waited for and collected. Filmed on the Android emulator, content was 85 to 381 pixels away
from the keyboard in every frame of a slide. On iOS UIKit holds the main thread for half a second as
the keyboard comes, so the first five frames of the slide had the fields under it.

The two have to be collected by the compositor in the same pass, and what is under the app's control
is when its frame goes out, not when the system moves the keyboard.

## Decision

**iOS: the keyboard's own animation.** When UIKit says that the keyboard is about to move, the
screen is laid out at once for where it ends. Each layer that changes place by it gets an additive
copy of the animation UIKit gave the keyboard, taken from a view pinned to `keyboardLayoutGuide`, in
the same transaction. The render server plays both, with no frame of ours in between. When the
keyboard turns UIKit adds another animation and leaves the first, so the last is the one that is
copied. When it adds none the keyboard is gone at once, and the layout goes out before UIKit
returns. While the scene is on Metal the layout follows frame by frame, as before.

A keyboard that is there and gets a row over its keys has no animation for that step either, and so has the
screen (version 2.3). A copy of the last one, on its way still, held the screen up to 27 points off. What UIKit
brings a moment after the keys counts from the start: a row with passwords (ADR-0147) and a bar with a return
key (ADR-0149).

UIKit says all this from inside the call that gives or takes the focus, so those calls are made once
the app's own is over.

The pinned view is made right before the first keyboard: as a field of the app takes the focus, or as a
touch goes to a view of somebody else that takes text, such as a page of the web (version 2.4). The first
use of the guide in a window loads the code of the keyboard, and an app did that as it opened, for a
keyboard that might never come. From version 2.2 on it was made as UIKit said that a keyboard comes. That
is in time on iOS 27. On iOS 18 the guide does not move for a keyboard that is on its way by then, and the
first one of each start covered its field.

**Android: the app moves the keyboard.** As a field is entered or left, and as the user goes back,
the activity asks for the keyboard with `controlWindowInsetsAnimation`, and nobody else moves it
until the slide is over. A step of the slide is a pair, a frame and the place of the keyboard that
the frame makes room for, and goes out in this order:

1. The frame is drawn, and the render thread waits until the GPU is through with it.
2. It waits until the compositor has taken the pair before (`ASurfaceTransaction_setOnCommit`). A
   compositor that is late takes every move of the keyboard at once but one frame at a time, and the
   content would stay a step behind from then on.
3. If the compositor is about to collect, it waits for that to pass.
4. On the main thread of the activity the frame is handed over and, when nothing holds it up any
   more, the keyboard is moved. Nothing comes between the two.

However long a frame takes, the keyboard waits for it. A slide that is turned goes on from where the
content is. A slide by one step per frame makes a slow device slide in fewer steps, and in the same
time.

**A field goes with the keyboard from the moment that it gets near** (version 2.5). It keeps the 8 points
between them in each step. It moved once it was covered, and by 8 points more than that, so with a keyboard
that comes in many steps, as on Android, it went up in jumps of 8 points where the slide is slow.

**Android: what the system moves.** When the input method hides itself, or control is refused, the
whole way is told as it sets off, its curve and its start. A frame is drawn for where the keyboard
will be, held, and shown as the system reports that it got there.

So it goes with a keyboard that the window does not control yet, as when a field gets the focus
while the app opens. Android 17 does not answer a request to move one, with a yes or a no, and shows
it by itself later. The activity asks for control only once an `OnControllableInsetsChangedListener`
tells that the window has it, and otherwise for the keyboard to be shown or hidden. Before, it
waited for the answer from then on: the back key did not hide the keyboard, and one that came up in
two steps ended over the field.

It also takes a control back before that began, when it hides the keyboard by itself, and tells so in the
middle of it. Whoever asks it for another motion right there gets an exception. On Android 15 an app **closed**
by that if the user went back while the keyboard was on its way up (version 2.6). So the activity asks after it.

The system lets go of a hidden keyboard's surface some half a second after it is gone. If the app is
bringing it back by then, the one it holds is replaced by another with no word: all stands still
until that one is in hand.

`focused(signal)` gives a field the focus from code, which brings the keyboard the same way.

**A finger that scrolls content into the keyboard takes it along** (version 2.0), where the element
asks for it with `keyboard_dismiss(KeyboardDismiss::Interactive)`. It takes hold where the element
ends, so a bar between the two goes with the keyboard. Let go, the keyboard goes on the way the
finger was going, at its speed, and if the finger rested, back up when more than half is there. The
shell asks the app which finger drags it and from how far above; the app hears of nothing but its
safe area.

- **Android.** The app takes control as the drag begins, with the finger still above, for the
  control comes a refresh or two later. Until the finger is in the keyboard it is held in its place.
  Each refresh in which the finger moved is a pair as those of a slide.
- **iOS.** Only the pan of a `UIScrollView` moves the keyboard. A hidden one adds its recognizer to
  the app's view when a keyboard first comes, and lets it begin if the app says so. After each touch
  what is over the keyboard is laid out for where UIKit has it, with what the touch scrolled, in the
  same turn of the run loop.

**The back gesture of Android pulls the keyboard down** by up to a tenth before it closes it, as the
input method did by itself (version 2.0). Android 17 tells an app when the gesture starts and ends,
and leaves its progress to the window, which gets the touches. The app's own queue of input takes
them from the window, so the progress stayed at 0, here and in a `Stack` (ADR-0032). It is now
worked out from the touches, which no longer go to the elements while the gesture lasts.

**An app hides the keyboard and the field stays as it is** (version 2.1), with `hide_keyboard()`,
for a panel of its own or to show more of the screen. The focus, the caret and what is selected
stay, and what a physical keyboard types still gets to the field. A touch in the field brings the
keyboard back, and so do the focus given to a field and `show_keyboard()`. The screen goes along as
in any other slide. A keyboard that is not on the screen is left alone.

- **Android.** The activity takes the keyboard away by the same slide. The view that has the focus
  of the input method keeps it.
- **iOS.** UIKit slides the keyboard away only as the field that it is for is left. So the native
  field lets go of the focus, with no word to the app. Once the keyboard is gone it takes the focus
  again, with an empty `inputView` in place of a keyboard until it is asked for. One that is hidden
  before it is on the screen, as when a field gets the focus, never comes.

## Alternatives Considered

- **An empty `inputView` at once**, for the native field to keep the focus all along. UIKit takes
  the keyboard off the screen in one frame, and the content came down alone in the next 20.
- **Leaving the native field without the focus** after that. What is typed on a physical keyboard
  that comes later would get to nobody.
- **A layout per frame, drawn ahead by a guess** of how long a frame takes. Right on average and
  wrong in most frames: 54 to 324 pixels away. Kept only for what the system moves, where the time
  is known.
- **Leading with no word from the compositor.** 0 to 5 pixels in one film and 180 in the next,
  depending on where in the refresh the GPU finished.
- **Moving the keyboard first.** On the emulator a frame is ready for the compositor 16 to 50 ms
  after it is handed over, and the keyboard was a pass ahead.
- **Taking the keyboard anew each time the system reports its controls.** It shows and hides it
  again in answer, and the two fight.
- **Taking control when the finger reaches the keyboard.** The keyboard stays behind for the two
  refreshes that it takes, and then jumps to the finger.
- **Taking something hidden along**, for the system not to think that the keyboard is leaving. It is
  what the source of Android 14 does with several types; on Android 17 control never comes.
- **Moving the iOS keyboard by the layer of its window.** It is what some apps do, on classes that
  UIKit does not publish.
- **A hardware accelerated window**, where the system merges the move of the keyboard with the frame
  of the views. The frames are ours and not the views', and the window would keep a second set of
  buffers.
- **A surface control of our own**, with frame and keyboard still in two transactions, but with a
  fence per buffer. It would make the emulator exact too. The loupe reads the window's own surface,
  and would need another source.

## Consequences

Android 17 emulator, `form`, where the compositor had the keyboard and which frame it showed, from
its own trace of each pass (`android.surfaceflinger.layers`):

| | Passes with the keyboard on its way | With the frame made for it |
| --- | ---: | ---: |
| Into a field and out of it | 12 | 12 |
| Into a field and back | 10 | 10 |
| 120 random taps in, out and between, some mid-way | 123 | 122 |
| 40 random taps with the input method not running yet | 30 | 29 |

In the last row the content also stood 82 pixels up for 127 ms, while the system put another
keyboard in place of the one that was coming. What is left is the emulator's: it may take a frame a
moment before the wait for it returns. No phone was at hand; there the driver should have nothing
left to do once the GPU is through. The trace also showed what no film did, content that went up for
one pass with no keyboard, when a field was left before the keyboard had come.

iOS 27 simulator, three films of 12 s with the focus given and taken 60 to 1500 ms apart, the same
sequence for both:

| | Aratu | UIKit, pinned to `keyboardLayoutGuide` |
| --- | ---: | ---: |
| Frames with both on their way, at most 2 px apart | 205 of 205 | 407 of 407 |
| Frames with the content up and no keyboard | 4 | 57 |
| Frames with the content below its place | 0 | 156 |

A slide on Android costs a frame per step even if nothing on the screen moves with the keyboard, and
one more refresh of delay as it sets off. The main thread of the activity waits for the frame to be
handed over, 3 to 20 ms on the emulator.

`examples/chat` on the Android 17 emulator at 120 Hz (version 2.0), filmed with `screenrecord`: in
which frames the field was as far from the keyboard as at rest, within 4 pixels.

| | Frames in which something moved | Together |
| --- | ---: | ---: |
| Dragged down in 4 s and let go | 144 | 144 |
| In 1.4 s | 71 | 70 |
| In 0.25 s, thrown | 23 | 22 |
| Let go at rest, and back up by itself | 113 | 113 |
| The back gesture, 0.9 s | 78 | 78 |

The two were apart by 5 and 7 pixels. Taken hold of ten times, the keyboard was on the screen in
every pass of the compositor. The first version asked for control twice in a row, and it was gone
for one pass each time.

On the iOS 27 simulator the same drag, three times in turns with an app that has a `UIScrollView`
and a bar pinned to `keyboardLayoutGuide`: the bar was a touch behind the keyboard in 11 of 105
frames, and in 11 of 110 of UIKit's. Another process shows the keyboard, and a frame may fall
between the two. The messages stayed within a pixel of the bar in all of them.
`crates/aratu-metal/tests/keyboard_drag.m` checks the layout after each touch.

With the pinned view made at the first keyboard (version 2.2), `examples/mail` on the same simulator was
idle 299 ms after its code was loaded, and 332 ms before (medians of 9 launches each, in turns). The view
was as high as one of UIKit's own in each of the 33 frames of that first slide in `examples/chat`.

On a simulator with iOS 18.3 the same first keyboard left the field where it was, 296 points under its top. Now
the two are 6 points apart in each of the 31 frames of the slide, as at rest (version 2.4).

Hidden and shown by the app three times each (version 2.1), on the same simulator: the field and the
keyboard were both on their way in 93 frames, at the same part of it but for 1.6 of 2,622 pixels.
On the Android 17 emulator at 60 Hz, drawn by the processor, they were in 50, as far from each other
as at rest within 4 pixels. No frame had one of them alone. What an input method composes ends as
the keyboard leaves, and for the 0.4 s that it takes on iOS the native field gets nothing from a
physical one.

## Prior Art

- [`controlWindowInsetsAnimation`](https://developer.android.com/reference/android/view/WindowInsetsController)
  and
  [Control and animate the software keyboard](https://developer.android.com/develop/ui/views/layout/sw-keyboard):
  the means of Android for an app that moves the keyboard by itself.
- [Adjusting your layout with keyboard layout
  guide](https://developer.apple.com/documentation/uikit/adjusting-your-layout-with-keyboard-layout-guide):
  the guide whose animation is copied on iOS.

## References

- [ADR-0026](adr-0026-text-input.md), [ADR-0030](adr-0030-an-activity-of-our-own-on-android.md),
  [ADR-0037](adr-0037-drawing-on-a-thread-apart-on-android.md),
  [ADR-0043](adr-0043-a-frame-at-once-after-a-rest.md)
- [ADR-0082](adr-0082-lists-that-start-at-their-end.md)
- `crates/aratu-metal/src/slide.rs`, `crates/aratu-metal/src/uikit/keyboard.rs`,
  `crates/aratu-metal/src/uikit/keyboard_drag.rs`,
  `crates/aratu-metal/src/uikit/hidden_keyboard.rs`
- `crates/aratu-android/java/dev/aratu/InsetsController.java`,
  `crates/aratu-shell/src/android/keyboard.rs`, `crates/aratu-shell/src/android/keyboard_drag.rs`,
  `crates/aratu-shell/src/android/back_swipe.rs`
