# ADR-0156: A Field with the Signs of a Mask

**Status:** Accepted
**Date:** 2026-12-29
**Version:** 1.0

---

## Context

A phone number, a card, a plate or a postal code is written with signs that nobody wants to type. A recipe told apps
how to put them in: an `effect` that took the digits out of the text, put them in groups and worked out where the
caret goes. Each app had to copy those forty lines, and they were right for one mask only. A mask with digits of its
own, as `+55 (##)`, took them for typed ones, and a Delete that reached a sign did nothing, as the sign came back at
once.

## Decision

### The mask is a text, and the signal has what was typed

```rust
masked_field(phone, "(##) ####-####|(##) #####-####").label("Phone").autofill(Autofill::Phone)
```

It is a `TextField` of `components`, with all that one has. `#` is a digit, `A` a letter from A to Z, which becomes a
capital, and `*` one of both. Any other sign is shown as it is, and so are these after a `\`. A `|` leads on to a longer
mask: the first one that has a place for all letters shows them. So the number of a house turns into that of a mobile
phone, and a CPF of 11 digits into a CNPJ, with one letter more.

The signal has "11987654321", and `check`, `on_submit` and `on_blur` get that too: it is what a server wants, and what
is compared. `masked(text, mask)` puts the signs into a text elsewhere, as in a list.

A mask of digits brings the keyboard for numbers, and one with letters turns the corrections of words off.

### An edit is looked for between two texts

The field knows the text that it showed, and gets the one that there is now, from a key, an input method, the clipboard
or the phone. What is gone between the two and what is new, up to the caret, is done to the letters alone:

- What is new goes where it was written. What has no place any more falls off at the end.
- A Delete that only takes signs takes the letter beyond them.
- Letters that fit nowhere change nothing, over a selection as well.
- What takes the place of the whole text is read as one. If it has too many letters, it loses the code of a country
  after a `+`, by the list of ITU-T E.164, and then its first ones, as a phone fills in "+55 11 98765-4321".
- A sign comes with the letter after it, and the caret stays behind its letter.

A test does 4,000 edits at random in a field and in a list of digits, and compares both after each.

## Alternatives Considered

- **Signs that are only drawn**, as in Compose, where the input method sees the digits alone. A field would have two
  texts then, and the places of one in the other for its selection, its handles, the reader of the screen and the
  input methods of each system. An app may already write in a field while somebody types in it (ADR-0026), and a mask
  needs nothing else.
- **A function from the text to the one that is shown.** It takes any form, and tells neither where the caret goes nor
  which digits are its own.
- **A pattern for each letter**, as `react-native-mask-input` has with regular expressions. Three kinds of letters are
  enough for the numbers that forms ask for, and they fit in one text that reads as what it shows.

## Consequences

### Positive

- The recipe is one line, and is right for any mask.
- A field without a mask does nothing for it.

### Negative

- Where a sign comes with a letter, the app writes in the field while the input method does. An input method of Android
  that composes a word starts again there (ADR-0026).
- On a computer, Ctrl and Z take back what was typed since the last sign and no more, as a text that the app writes
  has no steps before it.
- What fills from the right, as an amount of money, is no mask. `number_field` has the signs of its user for that.
- Which mask is right may depend on the first digits and not on how many there are, as with some cards. That has no way
  to be said.

## Prior Art

- [IMask](https://imask.js.org/guide.html): a mask in one text, with a sign for a digit, one for a letter and one for
  any, and the value without the others.
- [`MaskedTextBox.Mask`](https://learn.microsoft.com/en-us/dotnet/api/system.windows.forms.maskedtextbox.mask) of
  Windows Forms, whose language comes from the Masked Edit control of Visual Basic 6.0: a backslash makes a sign of what
  would stand for a letter.
- [`OutputTransformation`](https://developer.android.com/develop/ui/compose/text/user-input) of Compose: the state of a
  field has what was typed, and not what it looks like.
- [react-native-mask-input](https://github.com/CaioQuirinoMedeiros/react-native-mask-input): one of the alternatives.
- [libphonenumber](https://github.com/google/libphonenumber), by Google: the list of country codes was compared with
  its table.

## References

- [ADR-0026](adr-0026-text-input.md), ADR-0103 (what is selected in a field), ADR-0147 (what the phone fills in)
- `crates/aratu-components/src/field/masked.rs`, `examples/samples/src/samples/phone_number.rs`
