# ADR-0127: From right to left, where the layout ends

**Status:** Accepted
**Date:** 2026-12-27
**Version:** 1.0

---

## Context

Arabic, Hebrew, Persian and Urdu are written from right to left, and the interface of an app in them is
mirrored: rows begin at the right, a screen comes from the left, and the arrow of "Back" points to the
right. Aratu drew their letters in the right order (ADR-0059) and nothing else of it.

Everybody writes `padding_left`, `Corners::TOP_LEFT` and `offset([12.0, 0.0])`, as all toolkits have those
names. Who writes an app in English seldom thinks of Arabic, and does not see that a screen in Arabic is
wrong.

An app that runs from left to right is not to pay for this.

## Decision

**An app whose language runs from right to left is mirrored, and nobody has to say it.** The language is
the one that the app shows (ADR-0126), and not that of the phone: an app in English is not mirrored on a
phone in Arabic.

**`left` is where a line begins.** In a mirrored app `x` counts from the right in all that the app gives
and gets: paddings, margins, corners, borders, gradients, `offset`, `slide`, transitions, what a pan, a
touch or a pinch tells, the insets of `safe_area` and the place that an `element_ref` tells. An angle
turns the other way. So `offset(pan.by)` follows the finger, a slider fills from the right, and a stack
finds its way back under the right edge, with no `if` in any of them.

**The layout knows nothing of it.** It counts from where lines begin. `Host::place` gives each element its
place on the screen, and mirrors it there in its parent: `x = parent.x + parent.w - place.x - w`. From
then on the host counts as the screen does, with the letters, the pictures and the fingers. What goes
back to the app is mirrored again. `host/mirror.rs` has the few functions that do it.

**The parent says where an element stands, and the element all else.** `.left_to_right()` keeps an
element, and all in it, as it is written: a player, a map with pins, code. The element itself is still
placed by its parent.

**What an `image` shows is never mirrored.** It has a place, corners and handlers as any element. A `canvas`
is one that runs from left to right by itself: a finger draws on it, so what it does is told from the side
that the drawing begins at. A shadow falls to the same side, as the light does.

**Texts start at the right**, whatever their letters are, as those of both systems do. A line has the
direction of its first letter by the rules of Unicode, or from right to left if two in five of its
letters are written so. "iPhone" at the start of a sentence in Arabic does not turn the sentence around.
A line without such letters, as a telephone number, stays from left to right.

**An icon says whether it points along a line**, with `directional()`. Twelve of `icons` do: BACK, BOOK,
CHAT, LEFT, LIST, NOTE, REDO, REPLY, RIGHT, SEND, SIGN_OUT and UNDO. A pause, a magnifier and a chart do
not. The spinner turns clockwise in each language, and hours are at the left of minutes.

## Alternatives Considered

- **`start` and `end` beside `left` and `right`**, as SwiftUI, Compose and Flutter have them. In Flutter
  `EdgeInsets.only(left: 8)` stays at the left, and an app is right in Arabic once each of them is an
  `EdgeInsetsDirectional`: the widgets of Flutter themselves were changed one by one. Most people write
  `left`, and nothing would tell them.
- **To mirror the layout and leave gestures and offsets to the app**, as SwiftUI does. By what is told in
  the forums of Apple, the swipe back of a `NavigationView` and the gesture of `swipeActionsContainer`
  stay on the other side than what they move. React Native swaps `left` and `right` in styles by itself,
  as here, and leaves what a gesture tells as it is.
- **To mirror the whole picture**, as the last thing before the screen, and the letters and images once
  more. The host would not change, but all that counts within a text would: carets, selections, links,
  handles and the menu over them. An element that runs its own way in it would need the way chosen here
  as well.
- **To give the layout a direction**, as Yoga and Taffy have it. Each rule of it gets a case more, and
  layouts by rules of an app (`Arrange`) would have to think of it.
- **The direction in each element.** The host asks the elements around instead, and only if there is one
  that runs its own way. That is a few steps for each element that is placed, in such an app alone.

## Consequences

### Positive

- An app is right in Arabic without a line written for it. The shopping example has one test for it.
- The random screens and walks of the tests are mirrored in one of three, half of the random trees
  have elements that run their own way, and all of them turn around in the middle. Another test lays
  60 random screens over their own mirror image.
- An app from left to right pays nothing: a frame that scrolls takes as many instructions as before,
  give or take 0.2%, and mounting an element 0.2% fewer. The first version took 1.5% more for that
  frame, and 3% for one with a new row. Since then `Host::place` is compiled twice, once without the
  mirror, and the other places ask one flag, or none if nothing goes across.

### Negative

- Who knows `left` as the left side of the screen has to read this once. `aratu docs leading` and
  `aratu docs RTL` lead there.
- What a handler tells on a row is counted from the right, also when a drawing in that row is not. The
  handler belongs on the `canvas` itself, or the row says `.left_to_right()`.
- The insets of `safe_area` are those of the app, and wrong by a notch in an element that is as wide as
  the screen and runs its own way, on a phone that lies on its side.
- A native view gets its direction from the system, which is that of the app but where the app has none
  of the languages of its user.

## Prior Art

- [UAX #9](https://www.unicode.org/reports/tr9/), the Unicode bidirectional algorithm.
- [`I18nManager`](https://reactnative.dev/docs/i18nmanager) of React Native: `left` is `right` by
  itself in the styles of a mirrored app, as here.
- [`EdgeInsetsDirectional`](https://api.flutter.dev/flutter/painting/EdgeInsetsDirectional-class.html)
  of Flutter, with
  [its stepper changed to it](https://flutter.googlesource.com/mirrors/flutter/+/ea8da05f25492ef49c1550b87b06a319bfe58f62%5E%21),
  and
  [`absoluteOffset`](https://developer.android.com/reference/kotlin/androidx/compose/foundation/layout/absoluteOffset.modifier)
  of Compose, beside its `offset`: names for each way, which is the first of the alternatives above.
- On SwiftUI: [the swipe back](https://developer.apple.com/forums/thread/704049) and
  [the swiped row](https://developer.apple.com/forums/thread/845319).

## References

- ADR-0059: one text engine over HarfRust
- ADR-0098: lists from left to right
- ADR-0126: the words of an app
- `crates/aratu-ui/src/host/mirror.rs`, `crates/aratu-ui/src/tests/mirrored.rs`
