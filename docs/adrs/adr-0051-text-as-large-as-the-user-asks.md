# ADR-0051: Text as large as the user asks

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.1

---

## Context

People who read with difficulty ask their phone for larger text: Android's font size, iOS's text
size and its larger accessibility sizes. Android's views take it by themselves, as text sizes are
written in `sp`, and so do React Native's and Flutter's texts; on iOS an app takes it if its fonts
are the system's preferred ones. Aratu's texts had the size the app wrote, whatever the user asked.

## Decision

**The view says how much larger than written text is.** `View::text_scale` comes from Android's
font scale, read when the app starts and on each change of the configuration, which the activity
now takes itself with `fontScale` among the changes it handles, and from `UIFontMetrics` for the
view's trait collection on iOS, whose change asks for a layout. The desktop's is one.
`Config::largest_text` bounds it, two by default, and one keeps an app's text as written.

**Every text follows, from the first frame.** A text is made at the size and line height it was
written with times the scale. Without a line height, its font gives one (ADR-0093). When the scale
changes, every text is laid out again, and text areas keep room for as many lines as they had, at
the new size. `text_scale()` is a signal, for an app to size what holds text: the height of a list's
rows.

## Alternatives Considered

- **Leaving it to the app**, as UIKit does with fonts that are not the preferred ones. Most apps
  would not, and those who need it most would read the smallest text.
- **A size per text that follows or not.** Android and React Native follow everywhere unless told;
  the bound covers an app that cannot grow, and the signal one that grows some things only.
- **Android's curve for large sizes**, which grows large text less than small text from Android 14.
  The scale here is the one the configuration gives, for all sizes alike.

## Consequences

A test has a text of 20 points and a text area of three lines of 20 written, at one and a half
from the first frame, 38 and 90 points tall, and 25 and 60 back at one.

On the Android 17 emulator `examples/form` took the largest font size but one, a scale of 1.24,
while open and in the same process: its title, counter, placeholders and button grew, and so did
its fields. iOS was built and linted, and not tried by hand.

Lists whose rows have fixed heights do not grow by themselves: their text may not fit at large
sizes unless the app sizes them by `text_scale()`.

## References

- [ADR-0023](adr-0023-text-from-cached-words.md),
  [ADR-0050](adr-0050-the-systems-appearance.md),
  [ADR-0093](adr-0093-rows-as-tall-as-their-font.md)
- `crates/aratu-shell/src/lib.rs`, `crates/aratu-shell/src/android.rs`,
  `crates/aratu-metal/src/uikit.rs`, `crates/aratu-ui/src/host.rs`, `crates/aratu-ui/src/element.rs`
