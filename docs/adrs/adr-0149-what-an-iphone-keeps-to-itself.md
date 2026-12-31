# ADR-0149: What an iPhone keeps to itself: a button to paste, and a return key

**Status:** Accepted
**Date:** 2026-12-28, amended 2026-12-31
**Version:** 1.2

---

## Context

Two things of an iPhone cannot be drawn by an app that draws itself.

Since iOS 16 the system asks its user each time that an app reads what another one copied, unless the text
comes from `UIPasteControl`, a button that the system draws and of which it knows that a person tapped it.

The keyboards for a number and for a telephone have no return key there. Whoever wrote the pages of a book
could not go on to the next field, nor say that they were done, without a tap somewhere else.

## Decision

### `paste_button` is the button of UIKit there, and one of the theme elsewhere

`paste_button(move |text| code.set(text))` is an element of `components`, with the `kind`, the size and the
corners of a `button`. On an iPhone it is a `UIPasteControl` in a view that is also its target, with the colors
and the corners of the theme. The control has no size of its own (`intrinsicContentSize` is 0 by 0 on iOS 27.0),
so a button of the theme that is not seen lies under it and gives it room. UIKit takes a look only for a new
control, so another theme makes another one. Everywhere else, and in `Headless`, it is a drawn button that reads
the clipboard as it is tapped.

`icon_only` is for a place beside a field, since version 1.1: the icon of the system in a circle, and elsewhere a
`round_button` with `icons::PASTE`. A screen reader says "Paste".

**What the system wants to see is given to it.** It judges a tap by what is drawn: how much of the control is
covered, how clear it is, whether its words can be read on what is behind them. The names for that are in the
libraries of iOS 18.3, and no documentation has them. So nothing of the app is drawn over the control, and a
kind that has nothing behind its words, such as `Plain`, gets the color of a second button.

A session (ADR-0133) has the text that was pasted, and where a `secure` field is on the screen only how many
letters it had.

### A bar over a keyboard without a return key

A field with the keyboard for a number, a decimal or a telephone gets the `inputAccessoryView` of UIKit: a
`UIToolbar` with one button, which says and does what the return key would, "Next", "Done", or what
`return_key` sets. One with an `on_submit`, whose return key says "return", has "Done". The words are in the 24
languages of the framework (ADR-0122), in a table of their own, which only an app for iOS has.

**It is a part of the keyboard.** `keyboardLayoutGuide` ends over the bar, and the screen follows that guide
(ADR-0044), so what is over the keyboard is over the bar. A keyboard that the app hides takes the bar along. Two
things of UIKit would show in some frames, both found on iOS 27.0 by where each layer was drawn:

- From a text to a number UIKit has the other keys at once, and brings the bar 0.1 to 0.4 seconds later. It tells of
  both, one after the other. A button over the keyboard went from 508 points to 534, and up to 490. The way back
  went over 464. So does a view of UIKit that is pinned to the guide, if a frame falls in between. Here a bar
  counts from the moment that a field with it has the focus, and one that is to go does not count and is not seen.
- As a keyboard with a bar has left, the guide ends as high as the bar, and then as low as the safe area without a
  word. The button came to rest 10 points too high. By the same rule it does not count there.

iOS 18 tells of the other keys before the guide is laid out for them. The bar counted on top of the keyboard that
was there, so a button over it went up by the 44 points of the bar and slid back in a third of a second. Since
version 1.2 the guide is laid out before it is read, if UIKit says that the change has no animation.

**A finger beside the button goes through the bar, since version 1.1.** iOS 26 made it clear but for the button, so
what is under it is seen. A finger there got to the bar, and nothing happened. Before iOS 26 the bar is not clear,
and keeps such a finger.

An iPad has a return key beside the digits, and Android has one in all of its keyboards: there is no bar.

## Alternatives Considered

- **A button of the theme that reads the pasteboard.** The system asks, each time.
- **`PasteButton` of SwiftUI.** It needs a hosting controller, and looks the same.
- **The icon beside the word, as the control has it at first.** Buttons of the theme have none.
- **The bar as an element of Aratu**, over the keyboard like any footer. It would come a frame apart from the
  keyboard when that is dragged, and an app would have to leave room for it.
- **`numbersAndPunctuation`, which has a return key**, in the place of the pads. Its keys are small, and it has
  letters a tap away.
- **A bar over every keyboard**, as some libraries have it. The others have the key.

## Consequences

- **An app without either pays for neither.** The words of the bar are in an app that calls `keyboard`, `autofill` or
  `secure` for a field, and what they weigh is in ADR-0147. A `paste_button` adds 26,096 bytes to the first app
  there for Android, and 33,072 to the one for an iPhone. In that is what finds a word in the language of the user,
  which other components need too.
- **Nobody has tapped the button.** The system takes only the tap of a person for it. A test on the simulator
  looks at what it is and at what lies over it, and hands it items as the system does.
- **The words on the control are those of the system**, in the language of the app and in a size of its own.
- **With nothing copied the control is pale**, by itself. The drawn button does nothing then.

## Prior Art

- [`UIPasteControl`](https://developer.apple.com/documentation/uikit/uipastecontrol): why it is there, its
  target, and how it may look.
- [`inputAccessoryView`](https://developer.apple.com/documentation/uikit/uiresponder/inputaccessoryview) and
  [`UIKeyboardLayoutGuide`](https://developer.apple.com/documentation/uikit/uikeyboardlayoutguide).

## References

- [ADR-0026](adr-0026-text-input.md), [ADR-0044](adr-0044-the-screen-and-the-keyboard-together.md),
  [ADR-0066](adr-0066-native-views-between-the-layers.md),
  [ADR-0122](adr-0122-words-of-the-framework-in-one-table.md)
- `crates/aratu-components/src/paste_button.rs`, `crates/aratu-ui/src/paste.rs`,
  `crates/aratu-metal/src/uikit/paste.rs`, `crates/aratu-metal/src/uikit/editor/bar.rs`,
  `crates/aratu-ui/src/host/fields/return_words.rs`
- The tests: `crates/aratu-metal/tests/paste_button.m` and `over_keyboard.m`
