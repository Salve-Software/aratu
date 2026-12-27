# ADR-0088: Elements changed by hand

**Status:** Accepted
**Date:** 2026-12-24, amended 2026-12-25
**Version:** 1.5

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
`remove` put it in place, and `set_text`, `set_color`, `set_background`, `set_border`, `set_radius`,
`set_layout`, `set_offset`, `set_opacity`, `set_scale` and `set_rotation` change it. It does nothing
once the element is removed.

There is no other tree. A new node is a draft (ADR-0076), as any child is before its parent is
mounted, so making one costs what describing it costs. `Element::node` puts one in a description,
and `ElementRef::node` gives the node of an element that was described.

**The tree changes at once, and the scene with the next flush.** Layout does not need the scene, so
`Node::frame` lays out what changed and tells the place of an element before anything is drawn,
which React's layout effects need. It counts the offsets, the scales and the scrolling around it, as
they will be drawn. However many calls there are, there is one frame.

**What is painted late still goes over the box that it is in.** The boxes of a layer are painted by
the number of their slots, and one that leaves gives its slot to the next. That was right while only
`each`, `show` and lists changed what is mounted, for each has a pane of its own. Nodes share the
pane of what is around them, or each parent would cost a pane of 632 bytes and a layer. So a store
gives the first free slot past another, and the free ones are bits, to find it at once. A background
that comes late takes a slot over those around it, and what is inside goes over it again.

**What an element paints is carried when it needs another pane.** An element that moves or fades is
drawn in a pane of its own (ADR-0012), and one that is not described so has none. It gets one the
first time that it leaves its rest, and an absolute element that shares a layer with others gets one
once there are layers in it. Boxes, pictures, texts with their selection, hosted views and the panes
inside go there in paint order, and keep their focus and their scrolling. The same is done when an
element is put in another parent. An element on the screen may go into a new one, whichever is put
first. Each commit places what came or moved from the outside in, so that nothing is carried twice.

**A node lasts until it is removed.** `Element::node` puts one in what is described: a row of a
list, an item of `each`, a page. When that goes by itself the node leaves it and waits, with its
focus gone and all the rest as it was: its texts, how far it scrolled, what is written in it. It may
then be put anywhere, also in a description again, so a list can take its cells from a pool, and a
view that opens again shows what it had. What fades out takes its nodes along until it is gone.
`Node::remove` is the other way around: it removes all that is in the node.

What waits is not in the tree. It is painted in a pane of its own with no opacity, which no backend
draws, no touch finds and no screen reader reads, and nothing there is laid out. A node of an
element that is not shown yet waits there too.

**An element can be described again.** `Node::describe` takes another description for an element
that is there. The element keeps what no description says: its place, its children, its focus, how
far it scrolled and the rows that it made. All the rest becomes what the new one says, also how many
rows there are and how those to come are built, so a layer needs no function for each property.
Layout, words, handlers and what screen readers get change at once. What takes a layer changes with
the next flush, and only once, however many times it was described. What is on its way goes on: a
layout that springs and a shared element in flight, which may get another key there.

**What a node reads ends with it.** A description with signals, `show` or a list works in a node.
Its effects belong to a scope of the node, made only for those that have any, which ends when the
element is described again. `Node::build` is for descriptions that create signals or effects, and
those have another scope that lasts as long as the node. Neither ends with the row or the view that
the node is in. A description has only the numbers of a spring: the signals that move an element
belong to it, so it does not matter in which scope it was described.

**A node that is an overlay has a place in the tree.** What is over the app leaves the tree when it
is shown. So the node is an element that takes no room and has the overlay in it: it can go before
others, move and wait as any node, and what is told to it is told to the overlay.

## Alternatives Considered

- **A function for each property of an element** that a layer calls with a closure over its own
  tree. It is what signals are, with their cost.
- **A batch of operations as data**, to cross into another language at once. The layer above can
  have it, and call these functions in a loop: a call takes 2 to 30 ns, with nothing to decode.
- **A pane for each parent**, as `each` has. It keeps the paint order with no new code, for 0.6 MB
  and a layer more per 1,000 parents.
- **Slots in the exact order of the tree**, so that also siblings that cover each other are painted
  in order. Putting one row first would move the boxes of all others.
- **Nodes that end with the scope that they were made in**, as signals do. A layer makes what is in
  a row while the row is built, and that is what has to outlive it.
- **Turning a node that waits into a draft again.** It would have no layer, and each property,
  effect and pane would need a way back.

## Consequences

The same 1,000 rows, medians of 15 in turns, no window, MacBook M4:

| | Described | Signals and `each` | By hand |
| --- | ---: | ---: | ---: |
| Mounted, ms | 3.28 | 16.1 | 3.26 |
| One text changed, ms | | 0.040 | 0.009 |
| One row more at the end, ms | | 0.097 | 0.030 |
| One row less in the middle, ms | | 0.221 | 0.146 |
| Two rows far apart swapped, ms | | | 0.027 |
| One row described again, ms | | | 0.009 |

The first time that a row of 7 fades, among 1,000, takes 0.002 ms, and the first time of all of them
at once 1.6 ms. After that all of them take 0.02 ms. All of them described again at once take 0.28
ms.

- **Siblings that cover each other** in the flow, as those that overflow do, are painted in the
  order they came, and not in that of the tree. Absolute elements are painted in order, as before.
- A node stays in memory until `remove`, also if it was never put in place, or if what it was in is
  gone. One made for a row that is not used again needs `on_cleanup(move || node.remove())`.
- 18 rows of 6 elements that all change their kind in each frame take 1.4 µs each with cells that
  wait for their turn, 1.8 with cells that are made again and 1.2 when they are described. It is the
  same with 1,000 more nodes that wait.
- An element that first moves or fades once it is there is painted over the ones after it in the
  flow from then on, also those that it did not cover before. One described with an `offset` is not.
- A text that is described again stays a text, and a field a field. Transitions and screens stay as
  they were first described, and so does a text that can be selected.
- What `show`, `each` and lists make in a node comes with the frame, so `Node::frame` before that is
  without it.
- A random test changes trees by hand and compares each frame with the same tree described at once:
  what is painted, and where nothing in the flow overlaps, also what covers what. When one fails it
  leaves steps out until it has the shortest story that does. It was run for over 100,000 stories of
  30 frames, and 18,000 more in which elements spring and fly, and are changed on their way. It
  found nine bugs that had nothing to do with nodes, among them a text wrapped for another width
  when it was measured out of sight, a text cut long before the end of its row, and content that
  opened under another item of a list in a new order.

## Prior Art

- [`Node`](https://dom.spec.whatwg.org/#interface-node) of the DOM: `appendChild`, `insertBefore`
  and `removeChild`.
- [`react-reconciler`](https://github.com/facebook/react/tree/main/packages/react-reconciler): what
  React asks of who shows its tree.

## References

- [ADR-0006](adr-0006-fine-grained-signals-instead-of-tree-diffing.md),
  [ADR-0010](adr-0010-placing-only-what-layout-changed.md),
  [ADR-0074](adr-0074-signals-for-other-languages-without-their-values.md),
  [ADR-0076](adr-0076-elements-in-their-columns-from-the-start.md)
- `crates/aratu-ui/src/node.rs`, `crates/aratu-ui/src/host/edits/`,
  `crates/aratu-ui/src/host/carrying.rs`, `crates/aratu-scene/src/free_slots.rs`
