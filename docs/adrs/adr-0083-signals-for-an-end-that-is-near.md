# ADR-0083: Signals for an End that is Near

**Status:** Accepted
**Date:** 2026-12-24
**Version:** 1.0

---

## Context

A chat shows a button that goes to the last message once the reader is far from it, and loads older
messages before the first one is reached. An endless feed loads more near its end. All of them ask
one thing of a list: is this end of it near?

`position` tells how far the content is from its start, and an effect that reads it can compare. The
app does not know the other end, which moves as rows come and are measured. And reading `position`
has a price. A fling is worked out ahead and played by the system (ADR-0036), and the app sleeps
until rows are due. That is only possible if nothing but elements that move follow the position: an
effect or a memo that reads it has to run in every frame, so the app draws all of them.

## Decision

**`near_start(within, signal)` and `near_end(within, signal)` keep a `Signal<bool>`** that says
whether that end is in sight, or no farther from it than `within` points. An element takes as many
as are asked for: one of 0 for a button, and one of 600 for what to load next.

They are told after layout, with the extent of what is shown in that frame. Content that all fits is
near both ends.

**A glide goes on without the app.** The places it goes through are known, so the app is woken at
the first one where a signal changes, as it is for rows that are due. Most of a fling needs no
frame, and what depends on the signal comes when the end does.

## Alternatives Considered

- **A signal with the distance to the end.** It answers more questions, and changes in every frame.
  Whatever compares it would keep the app awake, which is what `position` does already.
- **A closure for when the end is reached**, as `onEndReached` in React Native. It is called again
  or not depending on what happened since, which is where its bugs come from. A state can be read at
  any time, also by an element that comes later.
- **The index of the rows in sight**, as `LazyListState` in Compose. An app compares it with a count
  that it keeps, in rows that may be of any height, and it changes with every row.

## Consequences

A fling of 6,000 points a second over 10,000 points of content wakes the app three times at most
with a signal on it, and the signal changes in the step where the end is passed
(`crates/aratu-ui/src/tests/edge_watch.rs`). The random screens have four such signals on two lists,
and compare them with those of a screen mounted anew.

`examples/chat` loads older messages with one and shows its button with another. It followed
`position` before.

A list that is measured does not play its flings ahead, so there the signals save nothing.

What is loaded has to be taller than `within`. If the end is still near after it came, the signal
does not change, and nothing says that there is room for more.

## Prior Art

- [`rootMargin`](https://w3c.github.io/IntersectionObserver/#dom-intersectionobserver-rootmargin) on
  the web: an element counts as in sight some way before it is.

## References

- [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md),
  [ADR-0036](adr-0036-coasting-told-ahead.md),
  [ADR-0082](adr-0082-lists-that-start-at-their-end.md)
- `crates/aratu-ui/src/host/edge_watch.rs`, `crates/aratu-ui/src/host/glide.rs`, `examples/chat`
