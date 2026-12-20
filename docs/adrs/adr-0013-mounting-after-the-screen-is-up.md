# ADR-0013: Mounting After the Screen Is Up

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.0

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
- **No keyed list of mounted children yet** (`for_each`): a `show` per item is the only way.

### Neutral

- `LayerId`s are reused: holding one past `remove_layer` addresses whatever took its place.

---

## References

- ADR-0002, ADR-0006, ADR-0010, ADR-0012
- `crates/aratu-scene/src/lib.rs` (`Scene::order`), `crates/aratu-ui/src/host.rs` (`Pane`,
  `Region`)
