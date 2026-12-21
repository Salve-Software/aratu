# ADR-0026: Text input from the shell's keys and the input method

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.4

---

## Context

A form, a search box or a chat needs a field the user types into. Typing is more than keys: an
input method composes text before committing it (accents, Japanese, Chinese), shortcuts select,
copy and paste, and the caret has to sit between the right glyphs and blink. The shell only
delivered pointers, wheels and touches, and a label laid out from cached words (ADR-0023) keeps
no link from a glyph back to the bytes it came from.

## Decision

**Shell.** `Input` gains `Key` with `Modifiers` (shift, alt, and command: ⌘ on Apple platforms,
Ctrl elsewhere), `Text` and `Compose`. On desktop, a press whose winit event carries printable
text and no command becomes `Text`; a named key or a command shortcut becomes `Key`; winit's
`Ime::Commit` and `Ime::Preedit` become `Text` and `Compose`. `Cx::set_text_input` turns the input
method on with the caret's rectangle, or off. `Cx::request_frame_at` asks for a frame at a time:
winit's `WaitUntil` on desktop, a main-queue dispatch on iOS. `clipboard` reads and writes the
general pasteboard on Apple platforms.

**Text.** An editable paragraph stays on cosmic-text's buffer whatever its script, because its
glyphs keep their byte ranges. It answers the caret before a byte, the byte nearest to a point and
the rectangles of a selection.

**UI.** `text_input(value)` edits a `Signal<String>`. The edit is a text, a cursor and an anchor
in bytes on grapheme boundaries (`editing.rs`, on `unicode-segmentation`). Keys move and delete
by grapheme, by word with alt, by line with command, and extend with shift; command A, C, X and V
select all, copy, cut and paste. A press focuses the field under it and places the cursor; a
press elsewhere takes the focus away. A composition shows at the cursor until it commits and is
not written to the value. Enter calls `on_submit`. A value set from outside replaces the edit and
puts the cursor at its end. The field reserves two quads right after its background, for the
selection and then the caret, so they keep their paint order whatever is mounted later. The
caret blinks every 530 ms, solid while typing, on frames asked for by time.

`keyboard(kind)` asks for the keys that suit what the field takes (text, number, decimal, phone,
e-mail, URL), and `secure()` shows a dot per grapheme, keeps the value out of the accessibility
tree and the clipboard, and tells the input method not to learn it.

### iOS (version 1.3)

An invisible `UITextField` sits over the text of the focused field, with the same font size and
every color clear, and holds the keyboard. Touches pass through it to the view. The input method,
the hardware keyboard, dictation and the edit shortcuts act on it, so autocorrection, suggestions,
compositions and copy and paste are UIKit's; the field the app draws shows what it holds.
`textFieldDidChangeSelection:` and the editing-changed event pass its whole state on as
`Input::Edit`, as on Android, once per change, and what the app changes goes back to it. Return
submits and Escape takes the focus away. UIKit may answer a call the host makes before returning:
what it says then is told on the next turn of the main queue.

How far the keyboard covers the view becomes the bottom of the safe area while it is up, so content
padded by `safe_area()` rises above it. UIKit says where the keyboard ends and in how long, on a
curve it does not name, so the height is not computed: a view with no width is pinned between the
top of `keyboardLayoutGuide` and the bottom of the window, UIKit slides it inside the keyboard's
own animation, and before each frame the host reads the height its presentation layer has. A
`UIKeyboardWillChangeFrameNotification` wakes the clock, which rests again once the view stops.

Until version 1.3 the view adopted `UIKeyInput`, which has no autocorrection or compositions.

### Android (version 1.2)

The input method keeps the text itself there, in the editor of `AratuActivity` (ADR-0030). It
sends the field's whole state as `Input::Edit`, an `EditState` with the text, the selection and the
range being composed, and `Cx::set_text_input` gives the shell a `TextInput` with the caret and the
same state whenever the field, its selection or the focus changes. Line breaks become spaces, as
in a paste. A press on a focused field asks for the keyboard again, in case the user put it away.

A line runs under what is being composed on every platform, both under text the input method
marked in the field and under a composition shown at the cursor.

## Alternatives Considered

- **The keyboard's height computed from the notification.** It carries the end frame, the duration
  and curve 7, a spring whose parameters UIKit does not publish; a guess drifts from the keyboard
  by a few points in the middle and breaks when the system changes it.
- **`UITextInput` on the view.** Full control of the caret, the selection and the magnifier, for
  about forty methods that must answer for the text's layout. The hidden field answers for its own,
  and the app's field only mirrors a state it already shares with Android.

- **cosmic-text's `Editor`.** It has motions and selection, but it owns its buffer and its own
  idea of the text, while the field's value is a signal the app also writes.
- **Byte ranges in the word cache's glyphs.** Every label would grow from 16 to 20 bytes a glyph
  to serve the few paragraphs that are edited.
- **A frame on every tick while a field has the focus**, to blink. Two frames a second do the
  same.
- **Leaving the input method always on.** macOS would keep composing into the window when no
  field takes text.

## Consequences

`examples/form` with `--auto` writes a field a character a frame: 95.8 µs of UI work and 93 µs of
compositor updates per frame in the first run (M4, layers backend).

The field is one line: Enter submits and pasted line breaks become spaces. Text wider than the
field is not scrolled, and drags do not select yet. The safe area follows the keyboard on both
phones, a layout per frame for as long as it slides: 22 frames in a row, 17 ms apart, on the iOS
27.0 simulator, which draws at 60 Hz. The iOS field was checked there: autocorrection
turned "Teh" into "The", a suggestion was taken, emoji, delete and Return arrived; a composition
in another language was not tried there. An editable paragraph costs a cosmic-text buffer, as every
label did before ADR-0023.

## References

- [ADR-0023](adr-0023-text-from-cached-words.md)
- [ADR-0011](adr-0011-a-uikit-host-of-our-own-on-ios.md)
- [ADR-0030](adr-0030-an-activity-of-our-own-on-android.md)
- `crates/aratu-ui/src/editing.rs`, `crates/aratu-ui/src/host/fields.rs`,
  `crates/aratu-ui/src/field_tests.rs`
