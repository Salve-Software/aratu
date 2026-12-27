# ADR-0103: What Is Selected in a Field, as a Signal

**Status:** Accepted
**Date:** 2026-12-25
**Version:** 1.0

---

## Context

A field told the app its text and its focus, and nothing of its caret. An app could not select a
name for the user to write over it, put a mask on a number without the caret jumping to the end, or
offer the names that start with what is before the caret. A framework on top of Aratu could not
tell its own apps what is selected, nor what the keyboard is composing.

Two sides write it: the app, and the user with keys, fingers and an input method. Where both write
the text of a field too, as in the controlled fields of React, three things go wrong. A caret jumps
when the text comes back changed. A place in the text is of another text than the one it is used
in. And an app that writes back what it reads ends what the keyboard was composing, or goes on for
ever.

## Decision

**`.selection(signal)` binds a `Signal<Selection>` to a field, both ways**, as `.focused` does with
the focus. A `Selection` has an `anchor`, where it began, a `caret`, and what an input method is
`composing`, all in bytes of the text. It works for a `text` that can be selected too.

**The signal says it, also when the app replaces the text.** A field without the signal has its
caret after the new text. One with it keeps the caret where the signal has it, or at the end of a
text that is shorter. This is what `TextFieldValue` does in Compose. The signal cannot tell that the
app wrote the value that it had already, so a field that went to its end would jump for a mask whose
caret stays where it was.

**A text and a selection that are written in one `batch` both count, in any order.** The effect that
comes first finds the other half missing: a selection has no room in the old text and goes to its
end. It is asked for again once the text is there.

**What the field changes is told together.** An edit writes the text and the selection in one
batch, so an effect of the app never sees one without the other. What moves the caret alone, such as
a finger, is told as the frame starts.

**A place that the text does not have becomes the nearest one that it has**, between two letters as
a reader sees them, and the signal says that place from then on. No app can end in the middle of a
character by writing to it.

**`composing` is only read.** An app that writes another selection ends the composition with what
was written, as `setSelectedTextRange` does in UIKit. One that writes the same places without it, as
an app does that keeps them in a type of its own, changes nothing.

**A field tells only what differs from what it told or read last.** What the app writes back is what
it read, so nobody hears it.

**The focus goes to the end of the text while the signal has its default**, a caret at 0, which is
what an app writes that only wants to read it. With anything else in it the selection stays.

## Alternatives Considered

- **A handler, `on_selection`, and a method that selects.** One signal is what the text, the focus
  and the position of a scroll have, and it is the only way to write a text and its caret at once.
- **One signal with the text and the selection**, as in Compose. Every field would pay for it, and
  the text of most fields is read by what knows nothing of carets.
- **`Option<Selection>`, with nothing for a field that nobody touched.** Every reader would have to
  look for a value that is there but for the first moment.
- **The caret after a text that the app replaces, as in a field with no signal.** The first version
  did so. The caret of a mask that was asked to stay where it is jumped, as above.
- **To panic at a place out of the text.** An app gets there with one late write, and a form is not
  worth ending for it.
- **Offsets in characters or in UTF-16.** Rust takes the text apart in bytes, and so does the rest
  of the field.

## Consequences

- A field without `.selection` has no more to do than to find that no field has one.
- An app that sets a text and wants the caret after it has to say so, if the field has the signal.
- An app that gives a field the focus with the caret at the start of its text writes that with
  `update`, for `set` tells nobody of the value that the signal has already.
- An app that insists on a place that the text does not have, in an effect that reads the signal, is
  answered in each frame that is drawn. No frame is drawn for that alone.
- On a computer the text of a composition is not in the text of the field until it is over, so
  `composing` is an empty range at the caret meanwhile.

## Prior Art

- [`TextFieldValue`](https://developer.android.com/reference/kotlin/androidx/compose/ui/text/input/TextFieldValue)
  in Compose: the text, what is selected and what is composed, in one value.

## References

- `docs/adrs/adr-0026-text-input.md`: the fields, and the focus as a signal
- `docs/adrs/adr-0030-an-activity-of-our-own-on-android.md`: input methods that write in a field of
  the system
- `docs/adrs/adr-0041-selecting-text-by-touch.md`: selecting by touch, in a text too
