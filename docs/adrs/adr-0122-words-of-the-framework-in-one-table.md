# ADR-0122: Words of the framework in one table

**Status:** Accepted
**Date:** 2026-12-26
**Version:** 1.1

---

## Context

A few words come from Aratu and not from the app: "Back" on the button that goes back, "Loading" on
a spinner, "Move up" on a row that is put in order, "AM" and "PM" in the wheels of a time. They were
in English in the code of eight components and in `reorder.rs`. A screen reader said them in English
to everybody, and an app could not change those inside of a bar, a calendar or a list.

They have to cost nothing where they are not said, take no crate, and be in one place.

## Decision

**One table of text, a line for each language**, in `crates/aratu-ui/src/phrases.rs`. The words of a
line are in the order of the variants of `Phrase`, and `Phrase::Back.text()` returns one of them. A
new language is one more line, and a test counts the words of each.

**A label is a closure**, `accessibility_label(|| Phrase::Loading.text())`, so nothing is looked up
until a screen reader or a test asks. The line of the user is found once and kept in a thread local,
until the app is forgotten.

**24 languages**, which most phones are in: Arabic, Chinese (simplified and traditional), Dutch,
English, French, German, Hebrew, Hindi, Indonesian, Italian, Japanese, Korean, Persian, Polish,
Portuguese (of Brazil and of Portugal), Russian, Spanish, Thai, Turkish, Ukrainian, Urdu and
Vietnamese. All others get English. A region counts only where the words differ: `zh` and `pt`.

**`Phrase` is hidden from the documentation.** It is public for `aratu-components` alone, and not a
way to translate an app.

## Alternatives Considered

- **The words of the system** (`NSBundle` of UIKit, the resources of Android). They are in every
  language, but each system has others, with keys that are not documented and change between
  versions.
- **A crate for translations.** It loads files and picks plurals, for 23 words that have none.
- **A function that the app gives.** Every app would have to write them, and would find out that it
  did not from somebody who does not see the screen.

## Consequences

### Positive

- A screen reader says the same language as the rest of the phone.
- A row, a switch and a wheel take as many instructions as before (from -2.7% to +0.6%, within what
  varies from run to run).

### Negative

- The words were compared with those of macOS where it has them, and not read by people who speak
  the languages. **Mitigation:** a mistake is one word in one line.
- The table is 6.7 kB in the binary of every app that uses one of the words.
- Bengali is missing, and nobody has checked Persian and Urdu, which macOS does not have.
- On iOS an app that lists `CFBundleLocalizations` gets the first language of the user that is among
  them. One that lists none, as the template, gets the first one of the user, whatever it is: seen
  in the simulator of iOS 27.0 with `NSLocale.currentLocale`, and not on a phone.
- An app that is written in English alone has its few words of the framework in the language of the
  user.

## References

- ADR-0070: components in a crate over the elements
- `crates/aratu-ui/src/phrases.rs`
