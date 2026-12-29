# ADR-0070: Components in a crate over the elements

**Status:** Accepted
**Date:** 2026-12-22, amended 2026-12-25
**Version:** 1.2

---

## Context

`aratu-ui` has elements: boxes, texts, images, scrolls. Every example made its own buttons, bars and
sheets of them, each with its own colors, and none with everything a control needs: the state while
it is pressed, the role and value for a screen reader, haptic feedback, dark colors.

## Decision

**`aratu-components` uses only the public interface of `aratu-ui`.** Whoever does not like a
component can write another one with the same means, and what a component could not do became a
feature of the elements: overlays, tabs that keep their state, repeated animations, clipping.

**A component is a structure with methods that becomes an `Element`.** `button("Save", save)
.kind(ButtonKind::Secondary).disabled(is_empty)` is a `Button` with its own options, and
`impl From<Button> for Element` builds it when it is given to a parent. The compiler offers only the
options of a button, and the options of an element come after `Element::from`.

**The state is a signal of the app.** `switch(is_on)`, `slider(volume)`, `sheet(is_open, content)`
and `calendar(day)` take a `Signal` and write to it. The component has no copy of the state. An
effect on the signal sees each change, and `on_change` or `on_release` only those of the user.

**One theme for the app, in a signal.** `theme::accent()` and the others read the theme and the
appearance of the system, so a change of either repaints what uses them and builds nothing again.
Each color is a function, to be given wherever an element takes one.

**What covers the app has a layout root of its own.** `overlay` mounts its content above everything,
with the size of the window, wherever in the tree it was asked for, and the last one to open is on
top. Sheets, dialogs, menus and toasts use it, and take no space where they are written.

**A sheet takes another look** (version 1.1). `SheetLook` is the color over the app, the shadow, the
radius, the margins and whether there is a handle: a value that all the sheets of an app may share.
The color and the material of a sheet are apart from it, as they follow signals.
`SheetLook::FLOATING` was measured from UIKit on iOS 27. Such a sheet is 8 points from the sides and
from the bottom below its whole height, and goes to the edges on its way there. UIKit makes it
smaller and not narrower, to 96% on a phone 402 points wide, and so does this one: a finger that
takes it up moves and scales a layer, and only its height is laid out.

**A sheet goes back under the next one** (version 1.2), if its look `recedes`, as `FLOATING` does.
All of it was measured from UIKit on iOS 27. Both have to be at their whole height: the one behind
gets 32 points narrower as the next stops floating, and its top stays, 10 points over that of the
next. A third sheet hides the first one behind the second. The color over the app is there once, and
a sheet under another one gets a black of 12%, or 29% in dark mode, at any height. The sheets that
are open are in a signal of the crate, and each reads from the others how far they have come up.
Nothing in it is laid out for that: its layer is moved and scaled.

## Alternatives Considered

- **The controls of the system.** They look right at once, but a mount costs what the benchmarks
  show for UIKit and Views, and the same app has a different layout on each platform. `native_view`
  stays for what only the system has.
- **Options in a structure with `..Default::default()`.** It needs a name for every option at the
  call and does not take a closure where a value goes.
- **A theme passed down by context.** It allows two themes in one app, and costs a search in each
  component. Nobody asked for two.
- **Overlays in the pane of who opens them** (ADR-0024). They are cut by its clip and move when it
  scrolls.

## Consequences

`components` in the examples has them all on both phones and macOS, in light and dark. The look is
the same on every platform, which some apps will not want.

A component that is not used is not in the binary. `libmail.so`, which uses none, grew by 6,904
bytes with the crate and with the overlays, tabs and repeated animations that came for it.

An option of an element cannot be mixed with those of a component, as in `button(..).width(80.0)`:
it takes `Element::from(button(..)).width(80.0)`, or a parent.

## Prior Art

- [Builders](https://rust-lang.github.io/api-guidelines/type-safety.html#c-builder), in the Rust API
  Guidelines: a value with many options, made by a method for each.

## References

- [ADR-0024](adr-0024-absolute-elements-in-one-overlay-per-pane.md),
  [ADR-0050](adr-0050-the-systems-appearance.md),
  [ADR-0066](adr-0066-native-views-between-the-layers.md)
- `crates/aratu-components/`, `crates/aratu-ui/src/host/overlays.rs`, `examples/components/`
