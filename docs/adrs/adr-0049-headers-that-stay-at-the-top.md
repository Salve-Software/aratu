# ADR-0049: Headers that stay at the top

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.0

---

## Context

The headers of a `section_list` scrolled away with their rows. `UITableView` in its plain style,
`LazyColumn`'s sticky headers and React Native's `SectionList` on iOS keep the header of the section
at the top there, until the next header pushes it on. A list recycles its rows by index, all in one
layer, and a list that coasts is told to the scene ahead (ADR-0036): a header that stays has to move
against the list on frames the app does not make.

## Decision

**`section_list(...).sticky_headers()`.** The list mounts a copy of the header of the section at its
top, and of each header that reaches the top within the next 100 ms, the reach of ADR-0036. A copy
is built by the same function as the rows, as an element over them, in the list's overlay
(ADR-0024), with a pane of its own. The rows are as they were: a header is still a row, under its
copy.

**A copy goes down the list as far as the list goes past its header, and never past its section.**
How far is worked out where every pane is placed, from how far the list is scrolled, so a coast told
ahead takes the copies along in its tracks like any pane in the list, and frames do the same. The
place of a copy that stays is worked out whole from where the list is, so that it stands still in
the scene while the list moves under it.

**Copies come and go like rows.** As the list scrolls, a copy no longer needed shows another header,
and one more is mounted only when two headers reach the top within the reach. Readers read a copy in
place of its header's row, and a tap on it is a tap on its section.

**An empty layer is not moved.** The overlay that holds the copies holds nothing itself, and moved
with the list on every frame; the layers backend now moves a layer that holds nothing only once it
holds something.

## Alternatives Considered

- **Rows of two kinds**, headers with a pane of their own that stay as rows. Rows of one kind could
  not take the place of the other's, and every list would pay for kinds.
- **One header over the list, which changes when the next one arrives.** It changes at the frame the
  next header reaches the top, which a coast told ahead does not have: the app would have to wake
  then, or the header would scroll away for a few frames.
- **Coasting on frames for these lists**, as `UITableView` does. The app would wake on every refresh
  for what only moves.

## Consequences

The tests read a header at the top while its section is there, the next one pushing it on, each one
once, and a tap on it as one on its section. In a throw told ahead, while the list went 2,000
points, the copy of the header at the top went from 40 to 150 points down the list, all its section
allows, and frames played the same way had a header at the top at every one.

On the Android 17 emulator, `examples/list` with `sections` in its script: the header stayed while
the rows went under it, was pushed on by the next, and a throw told ahead showed the same in the 58
frames filmed. The frames the flick finder took for unlike both of their neighbours were rows alike
a row apart.

On the Mac, on the layers path, `list --sections --auto`, 12 points a frame for 600 frames, six runs
of each in turns: 134 µs of work a frame against 126 without, medians of the runs' medians; the UI's
share 58.5 µs against 55.1, the rest in syncing two layers more. Before the copies were placed whole
and the empty layer left alone, the difference in syncing was about twice as large.

Only for `section_list`, whose heights are known; not for lists that measure their rows (ADR-0022),
nor across.

## Prior Art

- [`UITableView.Style.plain`](https://developer.apple.com/documentation/uikit/uitableview/style-swift.enum/plain),
  and [sticky headers](https://developer.android.com/develop/ui/compose/lists) in Compose: headers
  that stay while their section is there.

## References

- [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md),
  [ADR-0024](adr-0024-absolute-elements-in-one-overlay-per-pane.md),
  [ADR-0036](adr-0036-coasting-told-ahead.md)
- `crates/aratu-ui/src/host/pinned.rs`, `crates/aratu-ui/src/sticky_tests.rs`,
  `crates/aratu-ui/src/sections.rs`, `crates/aratu-metal/src/layers.rs`
