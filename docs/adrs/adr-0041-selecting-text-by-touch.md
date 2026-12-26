# ADR-0041: Selecting text by touch

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.3

---

## Context

A field is drawn by the scene and mirrored in a native one that nobody sees, which hears the
keyboard (ADR-0026, ADR-0030). A finger could put the caret somewhere and select a word with two
taps, and then do nothing with it: what native fields offer for that, handles, a loupe and a menu,
belongs to the native field, which does not know where the text is drawn.

## Decision

**The handles are the framework's own.** They are four quads in a layer above all others: Android's
drops, or the pins of iOS, in the field's `tint`. A finger that goes down near one has hold of that
end of the selection, before anything else hears of it. The end it has becomes the cursor and the
other the anchor, so going past the other end needs no case of its own. The row the end is on moves
along with the finger, from where they were when it took hold.

**What is selected may have a color apart.** It is the `tint` at a quarter of its opacity, or since
version 1.2 the `selection_color` as it is given, fixed or from a signal. Android's themes have two
colors there: in a Material 3 field on the Android 17 emulator the caret and the handles are
`#625B71`, and behind what is selected there is `#4F378B` at 60%.

**A tap puts the caret where the platform would**: on Android next to the letter under the finger;
on iOS, since version 1.3, at the end of the word, or before it if the nearest place is on either
side of its first letter. In a `UITextField` of iOS 27.0 with "INTERNATIONAL SEA", taps from 9 to
118 points after the start of the first word all left the caret at its end, and one at 4 points at
its start; with "WATERMELON SEA" the caret went to the start for taps up to 18 points, past its wide
first letter. A tap that leaves the caret where it was brings the menu on both.

**A finger that stays does what it does on each platform**: on Android it selects a word, and what
it passes after that; on iOS it takes the caret along, and brings the menu as it lifts only in an
empty field, where all there is to do is to paste. An element's own `on_long_press` comes first.

**A password is one word.** Two taps in a secure field select it all, and so does a long press on
Android: where its words end would tell of what is in it.

**The menu and the loupe are the platform's.** The field says where they go and the shell passes it
on:

- on iOS a `UIEditMenuInteraction` is added to the unseen field, which has the text, the selection
  and the actions, so UIKit offers what it would over its own: paste with no question asked, look
  up, translate, fill in. What an action changes comes back as any edit does. The loupe is a
  `UITextLoupeSession` over the app's view.
- on Android the menu is an `ActionMode` of the floating kind over the window. Its actions, and the
  same ones on a keyboard's toolbar, are done in the editor that mirrors the field. It offers what
  that of a `TextView` does, in its order: cut, copy, paste, share and select all. The loupe is a
  `Magnifier`, which copies from the window's surface and does so again on every refresh, as a frame
  comes one or two after the finger moves.

**A pointer that rests at an edge goes on.** Within 24 points of the edge of what a field shows, a
finger with a handle or a mouse that is selecting takes in one row more every 60 ms, or as much of a
line in a field of one, and what scrolls follows the caret as it does when typing.

**The menu is there while nothing moves.** It goes while a finger has a handle, or scrolls the page,
or the page coasts, and comes back over what is still in sight. Typing, a key, a mouse or losing the
focus put it away with the handles. If the user dismisses it, the platform tells the field.

**A text is selected as a field that takes no writing.** `text(..).selectable()` is a `text_area`
whose value is the text's content, fixed or reactive, and `read_only()` makes any field such. It
has no signal to write to, so nothing writes: typing, compositions, deleting, Enter, cutting and
what an assistive technology writes are dropped, and of what the platform says it holds only the
selection is taken, while its text is the same. It draws no caret, nothing blinks and no keyboard
comes. A long press or two taps select a word on both platforms, as a caret would have nothing to
do there; three taps a line; a mouse drags a selection, and the keys that move and select still do.
A finger's single tap takes the selection away and is a tap, so a selectable text in a row that
taps still taps it. Readers read it as text. The shells are told it takes no writing: on iOS the
unseen editor is then a `UITextView` that is not editable, so UIKit offers copy and what goes with
it but no cut or paste; on Android the editor says it is no text editor and has no input
connection, puts the keyboard away if it was up, and offers copy and select all; on the desktop the
input method is off.

## Alternatives Considered

- **`UITextInteraction` over a view that implements `UITextInput`.** It would bring the handles of
  iOS with their gestures. It asks for some forty methods, geometry included, for one platform, and
  the other would still need all of this.
- **Showing the native field's own handles.** They are drawn where TextKit or a `TextView` lays the
  text out, which has to match the scene's to the pixel, always.
- **A menu drawn by the framework.** It would look the same on both. On iOS, pasting from it asks
  the user for permission every time, and nothing of the system's would be in it.
- **Tinting the unseen field clear**, as it was hidden before. With something selected iOS showed
  that field's handles and selection in black over the scene's. It is now transparent as a whole.
  iOS 27 still showed the ball of its first handle, in blue and larger than ours, so since version
  1.3 the field also says that nothing of what it selects is on the screen.

## Consequences

Checked by hand on the iOS 27.0 simulator and on the Android 17 emulator: two taps and long presses,
both handles across rows and past each other, cut, copy, paste, select and select all from the menu,
the loupe while a handle moves, and a tap outside.

A field that nobody selects in pays nothing. One that is selected has one more layer, and its menu
and loupe cost what the platform's do.

What native fields do and this does not:

- Android does not guess more than a word, as its text classifier does for addresses and dates;
- what is selected cannot be dragged away;
- a loupe over a system older than iOS 17.

The selection had to keep its direction: UIKit tells it from its start to its end, and a selection
made backwards came back turned around, with the anchor moving along. What is told to the native
field is now remembered in its order.

Since version 1.1 the messages of `examples/mail` are selectable, and an answer quotes its message
under the field. On the Android 17 emulator a long press selected a word between drops, the menu
offered copy and select all alone, select all took the paragraph and copy put it where the
keyboard's clipboard offers it. With the keyboard up for the answer, a long press on the quote
selected a word and the keyboard went away in about 300 ms while the page stood still; none of the
29 frames filmed was unlike both of its neighbours. A tap on the answer brought the keyboard back.
On iOS the touches were not checked by hand, as the device tool could not reach the simulator.

A selectable text that only grows has no scroll element inside, as no area that only grows has
(ADR-0026, version 1.8). With one, three paragraphs of a page made seven layers of the scene against
two, since a scroll element has a layer and what follows it another. Without it, mounting 300
paragraphs took 1.74 ms selectable against 1.42 ms plain (median of 15 on the Mac), where it had
taken 3.25 against 1.95 ms.

Since version 1.3 `crates/aratu-metal/tests/fields.m` taps, holds and taps twice in `examples/form`
on the iOS simulator, and `TextMenuTest` selects a word and shares it on Android. The first of them
also found that a `UITextField` told of a caret at its end as it got the focus, before the one that
it was given: what it says while it gets the focus no longer counts.

## References

- [ADR-0026](adr-0026-text-input.md), [ADR-0030](adr-0030-an-activity-of-our-own-on-android.md),
  [ADR-0032](adr-0032-screens-stacked-by-one-position.md)
- `crates/aratu-ui/src/host/handles.rs`, `crates/aratu-ui/src/handle_tests.rs`,
  `crates/aratu-ui/src/selectable_tests.rs`, `crates/aratu-metal/src/uikit/menu.rs`,
  `crates/aratu-metal/src/uikit/loupe.rs`, `crates/aratu-metal/src/uikit/editor.rs`,
  `crates/aratu-android/java/dev/aratu/AratuActivity.java`
