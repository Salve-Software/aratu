# ADR-0052: Slots given back once a screen left

**Status:** Accepted
**Date:** 2026-12-21, amended 2026-12-26
**Version:** 1.2

---

## Context

The host keeps one column per property, indexed by node, and a slot per text (ADR-0010). A node
that leaves frees its slot for the next one; nothing gave the room back. The scene already did:
a layer taken out is reset, with all it held. So after a large screen left, the host kept as many
slots as it ever had: the high-water mark of the session, not what it shows.

A screen of 2,000 rows (4,004 nodes, 2,000 texts) pushed on a stack and popped left 4,009 node
slots with 762 KB of columns, 2,001 text slots of 416 bytes each with their strings and glyph
vectors, 952 KB, and the layout tree's slots for every node: a style of 248 bytes and two layouts
of 76 bytes each, besides its cache. UIKit and Android's views free a screen that leaves.

## Decision

**Most slots free for a second, and they are given back.** Once at least 1,024 nodes were freed
since the last time, and the free slots are more than twice those in use, the host waits one
second with no finger down; if it is still so, the next flush gives the room back. The run loop
wakes then (`compact_due`). A list that is cleared and filled again faster pays nothing.

**The free slots handed out lowest first, from when most are free.** The free slots are a stack;
when the host becomes sparse they are sorted once, so what mounts in the meantime takes the low
ones, and the slots past the last in use are all free.

**Cut, then rebuild the layout tree.** The columns and the text slots past the last in use are
cut and shrunk. taffy's tree cannot shrink, so a new one is made with the nodes in use alone,
each with its style, its measure and its children in order, and laid out in the same flush. Since
ADR-0054 the tree is two columns more, cut like the others, and nothing is laid out again.

**Panes give theirs back in the same way** (version 1.2), with what moves them. A pane is 760 bytes, and
each pose, each `show` and each scroll element has one.

**What left is named by nothing that comes after it.** New slots take a generation past every one
cut, so an assistive technology's id for a node that left never reaches the node in its slot. The
lists of nodes waiting to be restyled, recolored, drawn again or lit, and what each pane holds,
drop the slots cut: everything past the last in use is gone.

## Alternatives Considered

- **Giving the room back at once.** Creating and clearing 1,000 rows took 5.07 to 5.19 ms a round
  against 4.62 to 4.65 ms: the columns grew again every time.
- **A heap of free slots, lowest first, always.** A logarithmic cost on every mount and unmount,
  where sorting them once, when most are free, gives the same order.
- **Moving the nodes in use down** into the slots freed. Every effect, pane, list and handler names
  nodes by slot; the slots past the last in use are what a screen that left frees.
- **A smaller pane**, with the 216 bytes that only a scroll element needs in a box of their own. That is
  7% of what a pose takes, 65 KB in a shop with five tabs. But a step of a finger took 1 to 2% more
  instructions in ten apps, and a plan of the compositor 0.9%: a scroll element is asked for that part
  again and again.
- **The layout in Aratu's own columns**, through taffy's low-level traits, with no tree of its own:
  no second copy of parents and children, and slots cut with the rest. Much more work, with
  out-of-flow boxes and caches to keep as taffy does.

## Consequences

One second after the screen of 2,000 rows left, the host had 5 node slots and 890 bytes of
columns, one text slot and 500 bytes, and a layout tree of five nodes (`memory_tests.rs`).

Creating and clearing 1,000 rows 150 times, median of a round, interleaved with the commit before
on a MacBook M4 (`measure_repeated_row_text`, `measure_unique_row_text`, two rounds of two runs):
4.61 to 4.92 ms against 4.64 to 4.76 ms with the same text, 15.20 to 15.49 against 15.27 to 15.62
ms with texts of their own.

With the room given back after every four frees, at once, the whole suite of `aratu-ui` passed,
and 1,200 random screens of 40 rounds each looked as if mounted anew. Before the lists of waiting
nodes dropped the slots cut, one of them restyled a node past the end. With panes, the same check found
a list of overlays to be sorted again that named one that had closed.

Two seconds after the sixth page of 1,000 elements with a pose had gone, 248 KB were still held, and
1,049 KB before panes gave theirs back. Of pages with 1,000 hidden `show`s 61 and 838 KB, of 1,000
shelves nothing and 758 KB. What is left is used again by the next page: the graph of the signals (88
bytes for each signal, memo, effect and scope), the layers of the scene (128 bytes each) and the table
of the fields.

A screen that leaves while another, mounted after it, stays keeps its slots until that one leaves
too. The layout tree's cache is lost when it is rebuilt: the nodes in use are laid out again once.

## References

- [ADR-0010](adr-0010-placing-only-what-layout-changed.md),
  [ADR-0027](adr-0027-an-accessibility-tree-from-the-elements.md),
  [ADR-0032](adr-0032-screens-stacked-by-one-position.md),
  [ADR-0054](adr-0054-a-layout-engine-in-columns.md)
- `crates/aratu-ui/src/host/compact.rs`, `crates/aratu-ui/src/host/held.rs`,
  `crates/aratu-ui/src/memory_tests.rs`, `crates/aratu-scene/src/layer.rs`
