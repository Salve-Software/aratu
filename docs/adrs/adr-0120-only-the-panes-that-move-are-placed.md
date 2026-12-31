# ADR-0120: Only the panes that move are placed

**Status:** Accepted
**Date:** 2026-12-26
**Version:** 1.1

---

## Context

A pane is a group of nodes that move and are clipped together (ADR-0012). It began as the content of
a scroll element. Now every `offset`, `scale` and `opacity`, every `show`, `each`, closed overlay
and field has one, so a screen of an app has 30 to 60, and an app with five opened tabs 300.

All of them were placed whenever one had moved, and each was asked what of it is in sight: 700
instructions for each pane, twice for a step of a finger. Hidden tabs were no exception. They stay
mounted with opacity 0 (ADR-0032), so they moved along with a screen that slides, and counted
towards the 64 panes that may be baked (ADR-0034). With pages of 12 rows that have a switch, no push
was played by the compositor from the fourth opened tab on.

A text that changed had every layer of the app sorted anew, as each page of a stack or of tabs may
be over another, and the layout had placed it, where it was before.

## Decision

- **Whatever moves a pane names it** (`place_again`, `place_all_in`). There is no "something moved"
  any more.
- **Each pane has a byte of marks for the frame** (`host/panes/marks.rs`): it was asked for, all in
  it goes along, another part of it is drawn. The panes are gone through in their order, the one
  around first. One with no mark, in one that did not move, costs 25 instructions in each of the two
  walks.
- **A pane is compared with itself.** If it is where it was after it was placed again, what is in it
  stays. What may move only what is inside, as sticky rows and masks do, always takes it along.
- **What is put away with opacity 0 stays where it is until it shows** (`host/panes/hidden.rs`). It
  is not carried along and has no path in a plan of the compositor. All in it is placed as it shows.
  What others go by stays exact meanwhile: shared elements, the field that is written in, and
  `ElementRef::frame`, which works it out as it is asked for. A plan of the compositor counts only
  the hidden shared elements that a flight sets off from: the others are placed again as the app
  wakes at its end, so that a screen with photos in every tab is played as one without them.
- **A page remembers how far it reached** when it was last sorted among the others, and is sorted
  again once it reaches elsewhere (`host/floats.rs`).
- **A scroll element is asked for its position, its edges and its rows only if it has any** to tell.
- **The last layer in a pane is found in a few steps** (`top_layer`, version 1.1), for what opens there.
  All that is in a pane follows its own layers in the order. So it is looked for from the top, twice as
  far down each time, and then by halves. If that goes past all of it, the own layer of the pane is
  looked for. Before, each layer was asked from the top down, and a tab cost more for each tab that was
  open over it. The random trees and screens gave the same layer both ways.

`tests/placed.rs` counts the panes that are placed and how often layers are sorted. The random
screens and trees compare the result with the same screen mounted anew.

## Alternatives Considered

- **A list of the panes inside each pane**, to go only to those. No walk at all would be left. It is
  24 bytes for each pane, to be kept as panes open, close and are carried. Worth it once an app has
  thousands: for 1,000 the two walks are 50,000 instructions.
- **The last layer in a pane from its own one up.** That one is under all that is in the pane. A page of
  1,000 poses took a third more to be mounted.
- **The number of its pane as a mark on each effect that moves one**, so that a plan of the compositor
  does not look for it through the panes. That takes 9,437 of the 861,839 instructions of a plan in the
  shop with five tabs, once for each transition.
- **Leaving hidden panes out of the count of 64 only.** The push would be played, but each step of
  its plan would still place all tabs: 3.1 million instructions, not 975,000, in a shop with five.
- **Places relative to the pane around.** Nothing inside would ever have to be written again, but
  the compositors are given layers side by side, with a place in the window.

## Consequences

Instructions of the whole process for a frame, in a release build on a MacBook M4. The shop is an
app with a search, a cart and five tabs, all of them opened.

| | Before | Now |
| --- | ---: | ---: |
| A finger scrolls the page, each step | 154,489 | 33,297 |
| A finger scrolls a shelf, each step | 154,588 | 26,749 |
| A product opens: its way is planned | 3,111,281 | 975,438 |
| A product closes, the first frame | 86,386 | 33,093 |
| A letter is typed in the search | 465,067 | 194,460 |
| The keyboard comes up a step (Android) | 371,892 | 231,241 |
| One element moves among 1,000 that may | 681,000 | 60,000 |

With one screen and nothing more, a frame that scrolls takes 4,254 instructions, and took 4,346.

Five tabs with a screen of an app each, opened from the last to the first, take 8,985,000 instructions,
and 11,065,000 before version 1.1.

- A new way to move a pane has to name it. If it does not, the pane stays where it was. The random
  tests found each place that had been missed, two of them after 1,000 and 10,000 trees.
- A place that is worked out without placing the layers has to ask for all in the pane, or the
  comparison finds nothing new later. There are three: a plan, shared elements as a plan is taken
  back, and `place_hidden`.
- The layers of hidden content are in the scene where they were. A backend has to look at the
  opacity before the place. All do.
- A signal that an app gives to `measure` and writes into itself is put right once the size changes,
  and no longer in the next frame.

## References

- [ADR-0010](adr-0010-placing-only-what-layout-changed.md),
  [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md),
  [ADR-0032](adr-0032-screens-stacked-by-one-position.md),
  [ADR-0034](adr-0034-animations-baked-into-the-scene.md),
  [ADR-0040](adr-0040-only-what-is-near-sight-is-in-the-scene.md)
- `crates/aratu-ui/src/host/panes/marks.rs`, `crates/aratu-ui/src/host/panes/hidden.rs`,
  `crates/aratu-ui/src/host/coordinates.rs`
