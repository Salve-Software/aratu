# ADR-0026: Text input from the shell's keys and the input method

**Status:** Accepted
**Date:** 2026-12-28, amended 2026-12-31
**Version:** 1.15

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
general pasteboard on Apple platforms. Since version 1.9 macOS has a host of its own (ADR-0055):
AppKit's input context writes through `NSTextInputClient` while a field takes text, and a key goes
to it first; with no field, keys go straight to the app.

**Text.** Any paragraph answers where the caret before a byte stands, which byte is nearest to a
point and the rectangles of a range. Since version 1.5 the crate's own lines (ADR-0023) do it for
text that runs left to right: a glyph says how many bytes it is for, in the same 16 bytes as before,
now that its offsets are kept in 4,096ths of an em. The letters of a glyph that stands for several
share its width. Where a row broke inside a word a byte has two places, the end of a row and the
start of the next, so a caret also says which. Text with right-to-left runs is still answered for by
cosmic-text's buffer, on which every field was until then.

**UI.** `text_input(value)` edits a `Signal<String>`. The edit is a text, a cursor and an anchor in
bytes on grapheme boundaries (`editing.rs`, on `unicode-segmentation`). Keys move and delete by
grapheme, by word with alt, by line with command, and extend with shift; command A, C, X and V
select all, copy, cut and paste. A press focuses the field under it and places the cursor; a press
elsewhere takes the focus away, unless something there takes taps, so that writing goes on after a
button. A finger presses when it lifts without having dragged. A composition shows at the cursor
until it commits and is not written to the value. Enter calls `on_submit` if there is one. A value
set from outside replaces the edit and puts the cursor at its end. The selection, the caret and the
line under a composition are quads of the text's own layer, made the first time each is needed. The
caret blinks every 530 ms, solid while typing, on frames asked for by time.

`keyboard(kind)` asks for the keys that suit what the field takes (text, number, decimal, phone,
e-mail, URL), and `secure()` shows a dot per grapheme, keeps the value out of the accessibility
tree and the clipboard, and tells the input method not to learn it.

A field may have its focus in a signal, `focused(signal)` (version 1.7). Set by the app, it puts the
caret at the end of the field, or takes it away, and brings the keyboard or puts it away. It follows
what the user does, and says so once the field is unmounted, which leaves the focus with no field.

### Several lines (version 1.5)

`text_area(value)` wraps its text and is as tall as it, from `min_lines` up to `max_lines`. Enter
breaks the line, and submits with command held. Up and down keep the way across the caret had, home
and end stay in the row, and with command they go to the ends of the text. A mouse selects by
dragging, a word with two presses and a line with three.

A field is three nodes: its box, a scroll element in it (ADR-0012), and the text in that, on a layer
of its own. So text wider than a field of one line, or taller than an area may get, scrolls inside.
Since version 1.8 an area with no `max_lines`, which never scrolls, is two nodes, its box and its
text, on the layer of what it is in: a scroll element has a layer and what follows it another, so
each area cost two layers of the scene for nothing. What it shows is then its text's box, within
what it is in. The selection is at most three quads, the first row, the last one, and all that is
between.

Since version 1.15 an area with `max_lines` takes at most three fifths of what the keyboard leaves of the window, in
whole lines, and always its `min_lines`. The field of a conversation is at the bottom, and nothing scrolls it away.
Five lines at 200% on a phone of 320 by 568 points were 246 high where 295 are left: they covered all of the messages
and ended under the keyboard, and so did half of the button that sends them.

**What scrolls follows the caret.** After an edit, and when the view or what covers it changes, each
scroll element around the caret, from the inside out, moves as little as brings it into sight, and
above the keyboard (`reveal.rs`). Someone who scrolls away from it is left alone.

### From field to field (version 1.10)

**Enter goes on to the next field, and ends the last one**, unless the field has an `on_submit`.
That is what Android does by itself, and what every form on iOS writes by hand. Tab goes on too,
back with shift, around at the ends, and selects what is there. The order is that of the tree, as it
is read: the rows of a list by their index, and no field that is read only, hidden, in a screen
under another, or behind a dialog. The return key of the soft keyboard says what it does (`Next`,
`Done`), and `return_key` says something else, such as `Search`.

**`on_blur` gives the text of a field that is left**, also of one that goes away while it is written
in, such as with its screen. The keyboards for numbers have no return key on iOS, so an app that
keeps what was typed there needs to hear of it.

**What belongs to a field comes over the keyboard with it.** When a field gets the focus, or the
keyboard comes, the field is brought into sight with its label and its error. They are found in the
tree, so that a field with both is one whoever made it. An error that comes later makes room for
itself. Typing only follows the caret, so that a page moved by hand stays.

### How far a page goes for a field (version 1.13)

**What is in sight stays, and what is covered comes no further than it has to**: until there are 8 points
between it and the keyboard. The first version brought the most that is around a field, if it fitted. So a
field in a card went up with all of its card, also from where it was seen well.

- What counts is the field, and what ends within 44 points of it around it, with no other field in that: a
  label with the room before it, or an error of two lines. All that grows with the letters of the user. A
  button after the field does not count, as the return key does the same.
- What comes to a field that is written in may take 88 points, an error of three lines.
- In a text of more than four lines the line that is written in counts, and not all of the text.

Points that a page of 844 with a keyboard of 336 goes up, which leaves 508, and what the rule of UIKit and of
Compose gives: nothing for what is in sight, and else until the edges meet. Their field is alone, without a
label or an error, and in one of several lines the caret counts.

| | Version 1.12 | Now | By that rule |
| --- | ---: | ---: | ---: |
| In sight, at 150 to 198 | 0 | 0 | 0 |
| In sight, at 412 to 460, in a card with a text and a button that end under the keyboard | 112 | 0 | 0 |
| In sight, at 426 to 474, with a button below | 0 | 0 | 0 |
| Covered, at 652 to 700, among others | 200 | 200 | 192 |
| Covered, at 652 to 700, the last of a form with a button below | 200 | 200 | 192 |
| Covered, at 512 to 560, in that card | 212 | 60 | 52 |
| Ten lines at 466 to 712, the first in sight and written in | 212 | 0 | 0 |
| The same, the seventh written in | 212 | 133 | 125 |
| Three lines at 586 to 678, the first written in | 178 | 178 | 113 |

The last one differs: a field of a few lines is seen as a whole, with its border, like one of a single line.
SwiftUI makes room by its safe area for the keyboard, and does not document how far a scroll view goes.

### Steps back (version 1.12)

Command and Z take back what was written, and with shift it comes again, as with command and Y. A step is the part of
the text that was replaced, and not a copy of it: the letters of a word, what several presses of Backspace erase, a
paste, or a word that the keyboard corrected. What was selected is selected again. A field keeps 200 of them, of a
megabyte together. A text that the app sets has nothing before it, and a password has no steps. On iOS the hidden field
of UIKit does this, also with a shake and with three fingers, so that ours has none there. On Android the field takes
these keys ahead of the input method: Gboard would take back what was typed by itself, without the styles, and once in
a while all of it. A letter costs the same number of instructions as before.

### iOS (version 1.3)

A transparent `UITextField` sits over the text of the focused field, with the same font size, and
holds the keyboard. Touches pass through it to the view. The input method,
the hardware keyboard, dictation and the edit shortcuts act on it, so autocorrection, suggestions,
compositions and copy and paste are UIKit's; the field the app draws shows what it holds.
`textFieldDidChangeSelection:` and the editing-changed event pass its whole state on as
`Input::Edit`, as on Android, once per change, and what the app changes goes back to it. Return
submits and Escape takes the focus away. UIKit may answer a call the host makes before returning:
what it says then is told on the next turn of the main queue.

How far the keyboard covers the view becomes the bottom of the safe area while it is up, so content
padded by `safe_area()` rises above it. UIKit says where the keyboard ends and in how long, on a
curve it does not name, so the height is not computed: a view with no width is pinned between the
top of `keyboardLayoutGuide` and the bottom of the window, and UIKit slides it inside the keyboard's
own animation, which is what the content goes by (ADR-0044).

Until version 1.3 the view adopted `UIKeyInput`, which has no autocorrection or compositions.

A field of several lines has a `UITextView` behind it, as `UITextField` holds no line break. The
code that tells and hears both is the same, on what `UITextInput` gives them.

### Android (version 1.14)

The input method keeps the text itself there, in the `Editor` of `aratu-android` (ADR-0030). It
sends the field's whole state as `Input::Edit`, an `EditState` with the text, the selection and the
range being composed, and `Cx::set_text_input` gives the shell a `TextInput` with the caret and the
same state whenever the field, its selection or the focus changes. In a field of one line, line
breaks become spaces, as in a paste. A press on a focused field asks for the keyboard again, in case
the user put it away.

**That field is in another thread, so the two may write at once.** An app that puts a number in groups writes after
each digit, while somebody types the next one. What the app gives the other field has a number, and what is written
there comes back with the number of the last that it had seen. What was typed on top of an earlier text goes into the
newer one, and only that. Where both changed the same letters, those of the app stay.

**The input method begins again only if it has to**: for another kind of field, or as the app writes over a word that
is being composed. It did that at each change of the app, and lost what was typed meanwhile. For the rest it is told
where the caret is, as if somebody had moved it.

The alphabet was typed four times at each of four speeds, where the app makes capitals of what is written (Gboard 18.8
on the emulator with Android 17). Rounds that lost letters, of 16:

| | Before | Now |
| --- | ---: | ---: |
| On the keyboard of the screen, a letter in 50 to 150 ms | 7 | 0 |
| On a keyboard that is plugged in, a letter in 15 to 120 ms | 5 | 0 |
| The same if the app takes 80 ms for each, once it did not begin again | 12 | 0 |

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
- **Byte ranges in the word cache's glyphs**, as they were first thought of. Every label would grow
  from 16 to 20 bytes a glyph to serve the few paragraphs that are edited. A count, with offsets
  that take half as much, fits in 16.
- **Shaping a word again when a caret is asked for in it.** No label would pay anything, and each
  question would take tens of microseconds, several times a frame.
- **The scroll position in the field itself**, with its text moved by hand. A scroll element already
  clips, coasts, bounces and can be dragged.
- **A frame on every tick while a field has the focus**, to blink. Two frames a second do the
  same.
- **Leaving the input method always on.** macOS would keep composing into the window when no
  field takes text.

## Consequences

`examples/form` with `--auto` writes a field a character a frame: 95.8 µs of UI work and 93 µs of
compositor updates per frame in the first run (M4, layers backend).

A key in a text area takes 20 µs with 1 KB of text, 26 µs with 10 KB and 67 µs with 100 KB (M4,
`--release`, `time_typing_in_a_long_text`): only what changed is laid out and shown again (ADR-0023,
ADR-0040).

Handles, the menu to copy and paste and the loupe are in ADR-0041, and how the screen goes with the
keyboard on both phones in ADR-0044. The iOS field was checked on the iOS 27.0 simulator:
autocorrection turned "Teh" into "The", a suggestion was taken, emoji, delete and Return arrived; a
composition in another language was not tried there. On both phones an area took lines from the
keyboard's own Return, and the screen went up with the caret when they reached it.

## Prior Art

- [UAX #29](https://www.unicode.org/reports/tr29/): where a letter ends as a reader sees it, and
  where a word does.
- [`scrollRectToVisible`](https://developer.apple.com/documentation/uikit/uiscrollview/scrollrecttovisible(_:animated:))
  of UIKit and
  [`BringIntoViewSpec`](https://android.googlesource.com/platform/frameworks/support/+/refs/heads/androidx-main/compose/foundation/foundation/src/commonMain/kotlin/androidx/compose/foundation/gestures/BringIntoViewSpec.kt)
  of Compose: what is in sight does not move, and the rest by the least. The margin is ours, and that a label and
  an error count.

- Flutter, [`TextInputPlugin`](https://github.com/flutter/flutter/blob/main/engine/src/flutter/shell/platform/android/io/flutter/plugin/editing/TextInputPlugin.java):
  the input method begins again if the app changed what is being composed.
- React Native,
  [`ReactEditText`](https://github.com/facebook/react-native/blob/main/packages/react-native/ReactAndroid/src/main/java/com/facebook/react/views/textinput/ReactEditText.kt):
  each change of a field has a number, and a text that is older than the last one is left out. Here it is joined.

## References

- [ADR-0023](adr-0023-text-from-cached-words.md)
- [ADR-0011](adr-0011-a-uikit-host-of-our-own-on-ios.md)
- [ADR-0030](adr-0030-an-activity-of-our-own-on-android.md)
- [ADR-0041](adr-0041-selecting-text-by-touch.md)
- `crates/aratu-ui/src/editing.rs`, `crates/aratu-ui/src/host/fields.rs`,
  `crates/aratu-ui/src/host/reveal.rs`, `crates/aratu-ui/src/field_tests.rs`,
  `crates/aratu-metal/src/uikit/editor.rs`
