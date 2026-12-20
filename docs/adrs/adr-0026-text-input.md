# ADR-0026: Text input from the shell's keys and the input method

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.0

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

## Alternatives Considered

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
field is not scrolled, and drags do not select yet. iOS receives no keys until its host view
adopts `UIKeyInput`, and Android's soft keyboard is not shown; both get `request_frame_at`. There
is no accessibility for fields yet. An editable paragraph costs a cosmic-text buffer, as every
label did before ADR-0023.

## References

- [ADR-0023](adr-0023-text-from-cached-words.md)
- [ADR-0011](adr-0011-a-uikit-host-of-our-own-on-ios.md)
- `crates/aratu-ui/src/editing.rs`, `crates/aratu-ui/src/host/fields.rs`,
  `crates/aratu-ui/src/field_tests.rs`
