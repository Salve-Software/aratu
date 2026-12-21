# ADR-0041: Selecting text by touch

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.0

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

**A finger that stays does what it does on each platform**: on Android it selects a word, and what
it passes after that; on iOS it takes the caret along. An element's own `on_long_press` comes first.

**The menu and the loupe are the platform's.** The field says where they go and the shell passes it
on:

- on iOS a `UIEditMenuInteraction` is added to the unseen field, which has the text, the selection
  and the actions, so UIKit offers what it would over its own: paste with no question asked, look
  up, translate, fill in. What an action changes comes back as any edit does. The loupe is a
  `UITextLoupeSession` over the app's view.
- on Android the menu is an `ActionMode` of the floating kind over the window. Its actions, and the
  same ones on a keyboard's toolbar, are done in the editor that mirrors the field. The loupe is a
  `Magnifier`, which copies from the window's surface and does so again on every refresh, as a frame
  comes one or two after the finger moves.

**A pointer that rests at an edge goes on.** Within 24 points of the edge of what a field shows, a
finger with a handle or a mouse that is selecting takes in one row more every 60 ms, or as much of a
line in a field of one, and what scrolls follows the caret as it does when typing.

**The menu is there while nothing moves.** It goes while a finger has a handle, or scrolls the page,
or the page coasts, and comes back over what is still in sight. Typing, a key, a mouse or losing the
focus put it away with the handles. If the user dismisses it, the platform tells the field.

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

## Consequences

Checked by hand on the iOS 27.0 simulator and on the Android 17 emulator: two taps and long presses,
both handles across rows and past each other, cut, copy, paste, select and select all from the menu,
the loupe while a handle moves, and a tap outside.

A field that nobody selects in pays nothing. One that is selected has one more layer, and its menu
and loupe cost what the platform's do.

What native fields do and this does not:

- only fields can be selected in, not a `text`;
- Android does not guess more than a word, as its text classifier does for addresses and dates;
- what is selected cannot be dragged away;
- a loupe over a system older than iOS 17.

The selection had to keep its direction: UIKit tells it from its start to its end, and a selection
made backwards came back turned around, with the anchor moving along. What is told to the native
field is now remembered in its order.

## References

- [ADR-0026](adr-0026-text-input.md), [ADR-0030](adr-0030-an-activity-of-our-own-on-android.md),
  [ADR-0032](adr-0032-screens-stacked-by-one-position.md)
- `crates/aratu-ui/src/host/handles.rs`, `crates/aratu-ui/src/handle_tests.rs`,
  `crates/aratu-metal/src/uikit/menu.rs`, `crates/aratu-metal/src/uikit/loupe.rs`,
  `crates/aratu-android/java/dev/aratu/AratuActivity.java`
