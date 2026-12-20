# ADR-0013: Mounting After the Screen Is Up

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.1

---

## Context

**Current Situation:**
A screen was mounted once. `aratu-ui` kept its nodes in pre-order columns, the scene painted its
layers in the order they were created, and a store reused its most recently freed slot.

**Problem:**
Content that comes and goes (a panel that opens, a row a list needs when its box grows) has to be
mounted later. Three orders that mounting once gave for free then have to be kept on purpose:

- a quad painted by slot order must still paint after its parent's
- a layer made later must still paint between what comes before and after it in the tree
- an effect of unmounted content must not run again

**Requirements:**

- Mounting and unmounting cost in proportion to what is mounted, not to the screen
- What is unmounted leaves nothing behind: nodes, layers, slots, signals and effects
- The frame of a screen that mounts nothing pays nothing for the possibility

---

## Decision

- **The scene keeps paint order apart from identity** (`aratu-scene`). `Scene::order` lists the
  layers back to front; `insert_layer` puts a new one right above another and `remove_layer`
  takes one out and frees its id. The Metal and wgpu renderers draw in that order and drop the
  buffers of an emptied store; the compositor path restacks its groups by `zPosition` and hides
  the nodes of an emptied store. One conformance case covers it on the four stages.
- **A store gives out its lowest free slot.** Slot order is paint order, so a subtree inserted
  parent first paints parent first, into freed slots as well as new ones.
- **The host's nodes link to their children** and come from a free list, like its labels and
  panes. A node's index says nothing about where it is in the tree.
- **A pane takes its first layer when it opens**, right above everything its parent has painted
  so far, and its later layers go above the top of its own subtree. Where a layer paints
  follows from the tree, whenever it is made.
- **`show(when, child)`** is a node that opens a pane which neither scrolls nor clips. While
  `when` is true, `child` is built and mounted into it inside a reactive scope of its own; when
  it turns false the subtree is removed from layout, scene and host, the pane keeps only its
  first layer, and the scope is disposed. Panes mounted inside (a `scroll`, a `list`, another
  `show`) are closed with it, and a list's rows belong to the scope their list was mounted in.
- **The app's code never runs inside the host.** A condition only records what it wants; the
  flush that follows builds the content, mounts it and starts its effects, each step outside
  the host's borrow, and lays out again until nothing is wanted.

Locked in by `mounting_again_takes_the_slots_the_last_time_left`: content holding a `scroll` and
a `list` is unmounted and mounted 20 times, and the scene ends with the same layers and the same
quad slots. The timing test of a text change on a mounted screen did not move (write 5.9 µs,
flush 2.7 µs, against 5.6 and 2.5 µs before).

### Keyed children (version 1.1)

`each(items, key, child)` on an element keeps one child per item of a list, after the element's
other children.

- **A child is built once per key**, in a scope of its own, and stays mounted while its key
  stays in the list. It is unmounted, and its scope disposed, when the key leaves.
- **The list is read inside an effect**, which gives each key a small id and hands the host the
  ids in order, with a builder for the new ones. The host never sees the items or their type.
- **A change is applied in three steps**: unmount the children whose ids left, build and mount
  the new ones, then set the container's children in the order of the list. Moving a child
  changes its place in layout and nothing else.
- **The children share the pane their container opened**: they do not overlap, so the slot
  order among them does not matter.

1,000 rows of two labels each (`time_keyed_rows`, MacBook M4, `--release`, 3 runs):

| Operation          | Time             |
| ------------------ | ---------------: |
| create 1,000       | 17.6 to 18.7 ms  |
| append 1,000       | 15.3 to 16.0 ms  |
| replace 1,000      | 15.8 to 18.2 ms  |
| remove 1,000       | 1.2 to 1.3 ms    |
| clear              | 0.55 to 0.78 ms  |
| swap 2 of 1,000    | 127 to 132 µs    |
| remove 1 of 1,000  | 203 to 215 µs    |

The labels are most of the cost of a row: the same 1,000 rows with two colored boxes in place of
the two labels are created in 1.6 to 1.7 ms. Swapping and removing one still walk the whole list
once: the list is given as a whole, and its ids are compared as a whole.

---

## Alternatives Considered

1. **Keep pre-order columns and shift them on insert**: every index held by an effect would
   move; an indirection table on each binding's path to avoid it.
2. **A depth value per quad and a depth buffer**: order without slots or layers, but translucent
   quads still need back-to-front drawing, and the compositor path has no depth buffer.
3. **Hide instead of unmount**: no order to keep, but hidden content keeps its nodes, its layout
   and its effects running.

---

## Consequences

### Positive

- Conditional content, and a list that mounts rows when its box grows, on the same mechanism
- Unmounted content costs nothing: checked by slot and layer counts after repeated mounting

### Negative

- **Each `show` holds a scene layer** even while empty, to keep its place in the order: two
  compositor layers on that path, nothing on the GPU paths.
- **Siblings mounted at different times share a layer only in slot order**: two that overlap
  may paint in the order their slots were free, not in tree order. Nothing can make siblings
  overlap yet.
- **A keyed change costs in proportion to the list**, not to the change: 0.13 ms to swap two
  rows of 1,000.
- **A child does not follow its item**: it is built from the item its key first came with. What
  changes inside an item has to be a signal.

### Neutral

- `LayerId`s are reused: holding one past `remove_layer` addresses whatever took its place.

---

## References

- ADR-0002, ADR-0006, ADR-0010, ADR-0012, ADR-0015, ADR-0017
- `crates/aratu-scene/src/lib.rs` (`Scene::order`), `crates/aratu-ui/src/host.rs` (`Pane`,
  `Region`)
