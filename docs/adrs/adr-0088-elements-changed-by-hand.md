# ADR-0088: Elements changed by hand

**Status:** Accepted
**Date:** 2026-12-24
**Version:** 1.0

---

## Context

In Aratu an element changes because of what it reads (ADR-0006). A layer that already has a tree of
its own works the other way around: React, or an interface in another language, says to create this
node, put it before that one, change its text and take a third one out. Over signals that takes an
`each` in every parent and a signal for each property that may change, and most never do.

1,000 rows of 7 elements, with no window (MacBook M4, `ship`): 3.1 ms when they are described, and
14.5 when each one can change its background and its text that way.

## Decision

**A `Node` is an element that code holds.** `Node::new` takes the same description as anywhere else,
with its children in it or without, and gives a number of 8 bytes. `append`, `insert_before` and
`remove` put it in place, and `set_text`, `set_color`, `set_background`, `set_border`, `set_radius`
and `set_layout` change it. It does nothing once the element is gone.

There is no other tree. A new node is a draft (ADR-0076), as any child is before its parent is
mounted, so making one costs what describing it costs. `Element::node` puts one in a description,
and `ElementRef::node` gives the node of an element that was described.

**The tree changes at once, and the scene with the next flush.** Layout does not need the scene, so
`Node::frame` lays out what changed and tells the place of an element before anything is drawn,
which React's layout effects need. However many calls there are, there is one frame.

**What is painted late still goes over the box that it is in.** The boxes of a layer are painted by
the number of their slots, and one that leaves gives its slot to the next. That was right while only
`each`, `show` and lists changed what is mounted, for each has a pane of its own. Nodes share the
pane of what is around them, or each parent would cost a pane of 632 bytes and a layer. So a store
gives the first free slot past another, and the free ones are bits, to find it at once. A background
that comes late takes a slot over those around it, and what is inside goes over it again.

**What a node reads ends with it.** A description with signals, `show` or a list works in a node.
Its effects belong to a scope of the node, made only for those that have any. `Node::build` is for
descriptions that create signals or effects.

## Alternatives Considered

- **A function for each property of an element** that a layer calls with a closure over its own
  tree. It is what signals are, with their cost.
- **A batch of operations as data**, to cross into another language at once. The layer above can
  have it, and call these functions in a loop: a call takes 2 to 30 ns, with nothing to decode.
- **A pane for each parent**, as `each` has. It keeps the paint order with no new code, for 0.6 MB
  and a layer more per 1,000 parents.
- **Slots in the exact order of the tree**, so that also siblings that cover each other are painted
  in order. Putting one row first would move the boxes of all others.

## Consequences

The same 1,000 rows, medians of 15 in turns, no window, MacBook M4:

| | Described | Signals and `each` | By hand |
| --- | ---: | ---: | ---: |
| Mounted, ms | 3.28 | 16.1 | 3.26 |
| One text changed, ms | | 0.040 | 0.009 |
| One row more at the end, ms | | 0.097 | 0.030 |
| One row less in the middle, ms | | 0.221 | 0.146 |
| Two rows far apart swapped, ms | | | 0.027 |

- **Siblings that cover each other** in the flow, as those that overflow do, are painted in the
  order they came, and not in that of the tree. Absolute elements are painted in order, as before.
- A node that was made and never put in place stays in memory until `remove`.
- What moves or fades has to be described with `offset`, `opacity` or `scale` for now.
- A random test changes trees by hand and compares each with the same one described at once, in
  4,000 runs of 30 rounds. It found two bugs that had nothing to do with nodes: a selection painted
  under its card, and boxes left behind when a scroll element moved and its content did not.

## References

- [ADR-0006](adr-0006-fine-grained-signals-instead-of-tree-diffing.md),
  [ADR-0010](adr-0010-placing-only-what-layout-changed.md),
  [ADR-0074](adr-0074-signals-for-other-languages-without-their-values.md),
  [ADR-0076](adr-0076-elements-in-their-columns-from-the-start.md)
- `crates/aratu-ui/src/node.rs`, `crates/aratu-ui/src/host/edits.rs`,
  `crates/aratu-scene/src/free_slots.rs`
