# ADR-0044: The screen and the keyboard go together

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.0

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

UIKit says all this from inside the call that gives or takes the focus, so those calls are made once
the app's own is over.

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

**Android: what the system moves.** When the input method hides itself, or control is refused, the
whole way is told as it sets off, its curve and its start. A frame is drawn for where the keyboard
will be, held, and shown as the system reports that it got there.

The system lets go of a hidden keyboard's surface some half a second after it is gone. If the app is
bringing it back by then, the one it holds is replaced by another with no word: all stands still
until that one is in hand.

`focused(signal)` gives a field the focus from code, which brings the keyboard the same way.

## Alternatives Considered

- **A layout per frame, drawn ahead by a guess** of how long a frame takes. Right on average and
  wrong in most frames: 54 to 324 pixels away. Kept only for what the system moves, where the time
  is known.
- **Leading with no word from the compositor.** 0 to 5 pixels in one film and 180 in the next,
  depending on where in the refresh the GPU finished.
- **Moving the keyboard first.** On the emulator a frame is ready for the compositor 16 to 50 ms
  after it is handed over, and the keyboard was a pass ahead.
- **Taking the keyboard anew each time the system reports its controls.** It shows and hides it
  again in answer, and the two fight.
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

The back gesture no longer shows the keyboard peeking down as it is dragged, which the input method
does by itself from Android 15 on: the app hears the gesture first.

## References

- [ADR-0026](adr-0026-text-input.md), [ADR-0030](adr-0030-an-activity-of-our-own-on-android.md),
  [ADR-0037](adr-0037-drawing-on-a-thread-apart-on-android.md),
  [ADR-0043](adr-0043-a-frame-at-once-after-a-rest.md)
- `crates/aratu-metal/src/slide.rs`, `crates/aratu-metal/src/uikit.rs`
- `crates/aratu-android/java/dev/aratu/AratuActivity.java`, `crates/aratu-android/src/commit.rs`,
  `crates/aratu-shell/src/android/painter.rs`, `crates/aratu-shell/src/slide.rs`
