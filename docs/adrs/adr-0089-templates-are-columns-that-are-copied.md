# ADR-0089: Templates are columns that are copied

**Status:** Accepted
**Date:** 2026-12-24
**Version:** 1.0

---

## Context

The rows of a list are the same element with other words. A layer that has a tree of its own
(ADR-0088) makes each of their nodes from a description, and keeps the number of each one. For 1,000
rows of 7 elements, with no window (MacBook M4, `ship`), making the nodes takes 0.87 ms and showing
them 1.21. A layer above this one that compiles its screens, as React's can, knows which part of a
row never changes, and has nobody to tell.

## Decision

**A `Template` is what an element becomes in the columns of the host** (ADR-0076): links, layouts,
looks and shaped texts, each element before those in it. `Template::new` describes the element once,
takes those out and leaves nothing in the tree. `copy` writes them to as many slots in a row, with
no description in between, and gives a node that waits to be put somewhere, as a new one does.

**The numbers of a copy follow each other.** The slots of a copy are of one generation, so the
number of an element inside of it is that of the copy plus its place, and `Node::nth` is a sum. A
layer in another language works them out by itself, and keeps one number for each copy.

**What belongs to one element is not copied.** A closure hears one tap or reads one signal. A
template of an element that has any, or that makes its own content, is an error that says so. The
copies get theirs with `Node::describe`, one element at a time.

**Free nodes are bits, as free slots of the scene are.** Copies need slots in a row, so
`FreeSlots::take_run` looks for them, at 4,096 at most each time, and goes on from there the next. A
list of free nodes had to be sorted to find any. A node that is alone takes the first free slot,
which keeps the used ones together, and the end of the columns free to give back (ADR-0052).

## Alternatives Considered

- **`Node::copy`, as `cloneNode` in a browser.** Each copy would walk the links of the original,
  which would stay in the tree to be copied from. A template does it once.
- **An `Element` that can be cloned.** It has closures, and a clone of 328 bytes would still be read
  for each copy.
- **Handlers shared by all copies.** They would not know which one was touched.
- **Copying what is shown too**, the boxes in the scene and the places. Mounting boxes is 5% of the
  time of these rows and laying them out 9%. Half is texts, which are not the same in two rows.

## Consequences

Medians of 200 turns, MacBook M4, no window:

| 1,000 rows of 7 elements | Described | Copied |
| --- | ---: | ---: |
| With no words, ms | 0.68 | 0.17 |
| With three texts each, ms | 0.87 | 0.63 |

- What is left of a copy with texts is their words: 0.12 µs to shape each one from words already
  seen.
- A copy with one element that hears taps costs one description more.
- A template keeps its texts shaped. When the user asks for larger letters, they are shaped again
  with the next copy.
- The random test of ADR-0088 makes a third of its elements from templates, and compares them with
  the same ones described.

## Prior Art

- [The compiler of Solid](https://github.com/ryansolid/dom-expressions/tree/main/packages/babel-plugin-jsx-dom-expressions):
  what a component has that never changes is a template, which each copy clones.
- [`template`](https://html.spec.whatwg.org/multipage/scripting.html#the-template-element) in HTML.

## References

- [ADR-0052](adr-0052-slots-given-back-once-a-screen-left.md),
  [ADR-0076](adr-0076-elements-in-their-columns-from-the-start.md),
  [ADR-0088](adr-0088-elements-changed-by-hand.md)
- `crates/aratu-ui/src/template.rs`, `crates/aratu-ui/src/host/templates.rs`,
  `crates/aratu-layout/src/cutting.rs`, `crates/aratu-scene/src/free_slots.rs`
