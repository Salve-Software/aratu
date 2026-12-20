# ADR-0027: An accessibility tree from the elements

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.0

---

## Context

Aratu draws everything itself, so a screen reader sees one view with nothing in it. VoiceOver
and TalkBack need each element that means something: where it is, what it is, its name, its
value, and a way to activate it. Most of that is already known from the elements: a label's text,
a tap handler, a field's placeholder and text. Building and sending the whole description on
every frame would cost as much as the layout, and nobody uses it unless a screen reader runs.

## Decision

**Shell.** `Access` is an element as an assistive technology reads it: an id, its frame in the
window in points, a `Role` (text, header, button, image, text field), a name and a value.
`App::access` returns them in reading order and `App::activate` receives an activation by id.
`Cx::access_changed` says the tree changed.

**UI.** The host walks the element tree in order. A text is read by its content. An element with
`on_tap` is a button named by the texts inside it, joined with commas, which are not read again.
A field is named by its placeholder and valued by its text. `accessibility_label`,
`accessibility_role` and `accessibility_hidden` change or drop what an element exposes; an image
is read only when named. Frames add the shift of each pane on the way down, and an element with
no size, or cut away by its scroll element, is left out. Activating a button runs its tap;
activating a field focuses it. The screen calls `access_changed` after any change to the scene.

**iOS.** The host view is an accessibility container. When UIKit asks for its elements it builds
one `UIAccessibilityElement` per exposed element, with the traits of its role and its frame in the
container, and keeps the array until the app reports a change. Then it drops them, and posts
`UIAccessibilityLayoutChangedNotification` only if VoiceOver runs. An element's activation goes
to the app through the host.

## Alternatives Considered

- **AccessKit.** The common Rust layer, with adapters per platform. The versions at hand target
  objc2 0.5 on macOS, and there is no adapter for iOS among them.
- **A tree kept in step on every change.** It would cost a walk per frame with no reader; asking
  for it when the platform does keeps it free.
- **One accessibility element per glyph or per quad.** The scene has no notion of what a group of
  glyphs means; the elements do.

## Consequences

On the iOS 27.0 simulator the `form` screen reads as two texts, two fields named by their
placeholders and a "Send" button, at the frames the elements have; a tap on a field's exposed
frame focused it.

A field has no text field trait on iOS, so it is not announced as one until the view adopts
`UITextInput` for it. There is no macOS or Android bridge yet. Scrolling marks the tree changed on
every frame it moves, which a running VoiceOver answers by asking again. Element ids are node
slots, so an activation that arrives after its element was replaced reaches whatever took the
slot.

## References

- [ADR-0026](adr-0026-text-input.md)
- `crates/aratu-ui/src/host/access.rs`, `crates/aratu-ui/src/access_tests.rs`,
  `crates/aratu-metal/src/uikit.rs`
