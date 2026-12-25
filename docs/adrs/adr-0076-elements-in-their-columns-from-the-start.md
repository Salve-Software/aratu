# ADR-0076: Elements in their columns from the start

**Status:** Accepted
**Date:** 2026-12-23, amended 2026-12-25
**Version:** 1.2

---

## Context

An `Element` described a box and held its children, and a screen was all described before the first
box of it was mounted. A description has 352 bytes, and the `Vec` of the children starts with room
for four, so a tile with two texts took 1.4 KB and 2,500 of them 3.6 MB, for as long as the mount.

The allocator gives such memory back to the system in between. On the Android emulator the same
2,500 tiles took 983 page faults and 2.99 ms when they were described at once, and 70 faults and
2.44 ms when `each` built them one by one, which does more work. After 120 ms of rest, as an app has
between two taps, it was 16.2 ms against 12.4.

## Decision

`child` and `children` write what they get in the columns of the host at once: the layout in the
tree, the look of the box, and the text already shaped. What is left of the child is a **draft**, a
node with no layer, no pane and no parent. The parent holds the first and the last of its drafts,
linked to each other in the layout tree, and takes them as it is written itself.

- The properties that few elements have (handlers, motion, scrolling, images) stay in a list until
  the mount.
- What follows a signal goes to one list with its node, and is bound after the mount.
- The mount goes over the drafts in paint order, and gives them panes, layers and quads.
- An element that is dropped frees its drafts. If the host itself is what drops it, along with a
  closure, they are noted and freed in the next frame.

So the only descriptions in memory are those on the way from the root to the element being built.

**What few elements have is in a list with no gaps, and a column tells where** (version 1.1). It was
in maps by node, as were the shadows and borders of what is mounted. A place in a list takes 4 bytes
for each element, and only for apps that have any. To find one is to read a number, and what is not
there costs nothing to ask for.

**The columns grow 64 slots at a time** (version 1.1), since there are sixteen of them. Those that
tell where the text, the image or the pane of an element is take 4 bytes too, and took 16. They have
room for 1,024 elements from the start (version 1.2), which most screens never go past. A column
that doubles as it grows is copied, and leaves behind memory that was written.

**A description stays in a box** (version 1.2). It has 352 bytes, and each property that is set took
it and gave it back: a copy, that read as a whole what had just been written in parts, for which the
processor waits. An `Element` is the address of its description now. The box goes to the next
element once `child` has read what is in it, with only its layout and a few numbers to set again,
and 16 of them wait for a next one at most.

Drafts can exist before the root does. The root still is node 0, which is kept for it.

## Alternatives Considered

- **A pool of boxes for the elements, and no drafts.** The moves go away, and the 2.6 MB at once
  stay.
- **Room for one child to begin with.** Half of the memory, and one more move per child.
- **Columns of their own for the drafts**, copied at the mount. As much memory as the descriptions
  of a compact kind, and one more copy.
- **Keeping the iterator given to `children` until the mount.** Its data would have to be `'static`,
  and most lists borrow from what is on the screen.

## Consequences

The largest screens of xplat-benchmarks, built, laid out and placed with no window, medians of 9 in
turns with the version before:

| ms | Android, in a loop | | Android, after 120 ms | | macOS, after 120 ms | |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| | before | after | before | after | before | after |
| 2,500 tiles | 2.99 | 2.00 | 16.2 | 10.1 | 10.5 | 9.9 |
| 2,500 tiles, one by one | 2.44 | 2.50 | 12.4 | 12.0 | 10.9 | 9.2 |
| Cards | 1.42 | 1.14 | 6.6 | 5.4 | 6.3 | 5.9 |
| A plain page | 2.25 | 1.76 | 14.3 | 9.0 | 8.6 | 8.3 |
| A tree | 0.70 | 0.49 | | | | |

In a loop on macOS nothing changes (0.96 to 1.03). No page is faulted for them anymore.

To describe and mount a card of four boxes, one with a shadow and one whose color follows a signal,
takes 12,565 instructions, and to take it out 2,956 (1,000 of them, MacBook M4, 2026-12-25). It was
15,323 and 3,499 before the lists, the blocks of columns and the children placed by the measure of a
box (ADR-0054).

With the boxes, 1,000 rows that a parent takes one by one, in nanoseconds a row (MacBook M4,
`--release`; the first quartile of 60 mounts, medians of 5 runs in turns):

| | Before | In boxes |
| --- | ---: | ---: |
| Four boxes | 458 | 423 |
| Two boxes, a column and two texts | 958 | 916 |
| The same by hand (ADR-0088) | 983 | 953 |

The program that measures it is 16 KB smaller, for a property that is set writes in one place.

With the room, the first screen of an app with 60 rows of four boxes takes 466 ns a row, where it
took 500, and one of 200 rows 420 and not 446. An app with 200 rows of texts takes 190 KB less, and
one with 20 as much as before.

- Elements that wait for their parent, as in a `Vec`, are a box each: 1,000 rows of them take 3 %
  more to mount than before, and 15 % less to describe.
- Building an element needs the host of the thread, which it did not.
- Signals are bound children first. It was parents first, and nothing depended on it.
- The nodes of a parent are numbered after those of its children.
- The text system outlives a mount, and is told when its scene changes.

## References

- [ADR-0054](adr-0054-a-layout-engine-in-columns.md),
  [ADR-0059](adr-0059-one-text-engine-over-harfrust.md)
- `crates/aratu-ui/src/element/description.rs`, `crates/aratu-ui/src/host/drafts.rs`,
  `crates/aratu-ui/src/host/mounting.rs`,
  `crates/aratu-ui/src/host/by_node.rs`, `crates/aratu-ui/src/host/places.rs`
