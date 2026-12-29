# ADR-0040: Only what is near sight is in the scene

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.0

---

## Context

A `list` mounts the rows near its box and nothing else (ADR-0012, ADR-0022). A `scroll` mounts all
of its children, and a text is one element however long it is. An article of 100 KB had its 79,380
glyphs in the scene for the 1,500 that a phone shows: each was placed at mount and held by the
scene, and on the compositor's path every line was put together on a page of 4 bytes a texel. It
took 105 MB to scroll.

Native toolkits draw what a scroll view shows and a margin around it, and give the memory back as it
goes.

## Decision

Inside a scroll element, the texts and the images are in the scene only while they are near sight.
The elements stay mounted, with their layout, their state and what assistive technologies are told
of them. Quads stay in the scene too: there is one for an element at most, and a box is 48 bytes.

**A scroll element has a lit region**: what its box shows, an eighth of the box more at each end
along its axis, and, while it glides, all that it will show in the next 200 ms, which is known
(ADR-0036). When what shows leaves the region it is laid anew around it, and only then does anything
happen. A glide wakes the app 50 ms before that.

**Text comes by rows.** A text of up to four rows is lit whole. From a longer one, the rows that
come are emitted and the ones that leave give their slots back, where the next ones go. Each glyph
in the scene knows its row, so a text that moves on, or that is edited, changes nothing in the rows
that stay: an edit tells which rows are others (ADR-0023).

**Images come from further away**, as they are decoded while the app goes on: the region and three
tenths of its length at each end, which makes some half a box ahead.

**A scroll element inside another sees what the outer one lit** of it, not the window, so a carousel
far down a page has nothing in the scene. Elements that are moved by an offset, which have a pane of
their own, take the region of the one around them, stretched by twice as far as they ever moved.

Two kinds of pane light everything: lists, whose rows are mounted near sight already, and elements
that turn, grow or slide, whose places are not known from layout alone.

The random screens (`random_tests.rs`), after every change, are compared with the same screen
mounted anew on a host that lights everything.

## Alternatives Considered

- **Leaving out the elements themselves**, as lists do. Their state would go with them, and their
  height would have to be known or guessed before they are mounted. That is worth asking for, which
  is what `list` is for.
- **Backends that skip what is out of sight.** Each would do it again for every frame, on another
  thread on Android, and the scene would still hold and update everything.
- **Half a box at each end**, the first version, with 100 ms of a glide. Fewer and larger steps:
  seventeen lines at once took 1.5 ms of the main thread, and there was a third more to hold. An
  eighth alone made a throw cost twice the CPU, 11.2 against 6.2 ms a second, for waking the app
  more often. Lighting the way ahead instead brought it back.
- **All rows of a text emitted again at each step.** The rows that stayed went to other slots, and
  each of their runs was shown anew by another node.
- **Pages of coverage, a byte a texel, for text.** Core Animation tints no layer's contents through
  a public call.

## Consequences

`examples/article`, 200 paragraphs, some 100 KB, on a MacBook M4 (macOS 26.6.2, `--release`),
medians of interleaved runs. Thrown at 4,000 points a second and back, before any of this and with
the first version:

| | All in the scene | Half a box |
| --- | ---: | ---: |
| Process CPU, ms a second | 48.5 | 5.0 |
| Peak memory, MB | 105 | 35 |

Scrolled by 12 points a frame, with the first version and the one described here:

| | Half a box | An eighth, by rows |
| --- | ---: | ---: |
| Main thread per frame, 99th percentile, µs | 1,537 | 736 |
| Longest frame, ms | 2.8 | 1.3 |
| Peak memory, MB | 38 | 31 |

`time_a_long_page` (`cargo test --release -p aratu-ui time_a_long_page -- --ignored --nocapture`),
which has no backend:

| | Glyphs in the scene | Mounted in, ms |
| --- | ---: | ---: |
| A text of 100 KB, before | 79,380 | 5.3 |
| now | 1,806 | 1.7 |
| 210 paragraphs, before | 79,380 | 4.1 |
| now | 1,806 | 1.8 |
| 2,000 labels, before | 28,890 | 5.9 |
| now | 602 | 5.0 |

A frame that lights nothing new costs what it did, 0.1 µs. One that does goes over all of the texts
and images of its pane, some 20 ns each: 40 µs for 2,000 labels, every eighth of a box. Past tens of
thousands they will have to be found by their place.

The layout of a long text is still whole: its words, glyphs and rows take some 20 bytes a character,
and a megabyte takes 15 ms to mount. Native text views lay out what they show and guess the rest.

An image that takes longer to decode than the element takes to scroll half a box shows late, as in a
list.

The comparison with AppKit is in
[the long text benchmark](../benchmarks/2026-12-21-macos-long-text.md).

## Prior Art

- [`content-visibility`](https://drafts.csswg.org/css-contain-2/#content-visibility) of CSS: content
  that is skipped while it is away from the screen. There its layout is skipped too.

## References

- [ADR-0012](adr-0012-scrolling-as-a-layer-offset.md),
  [ADR-0023](adr-0023-text-from-cached-words.md),
  [ADR-0035](adr-0035-text-on-pages-the-compositor-reads.md),
  [ADR-0036](adr-0036-coasting-told-ahead.md)
- `crates/aratu-ui/src/host/light.rs`, `crates/aratu-ui/src/page_tests.rs`
