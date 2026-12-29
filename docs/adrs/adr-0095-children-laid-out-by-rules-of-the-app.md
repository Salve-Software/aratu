# ADR-0095: Children laid out by rules of the app

**Status:** Accepted
**Date:** 2026-12-25
**Version:** 1.1

---

## Context

`aratu-layout` has one way to lay children out, flexbox as CSS has it. Some layouts are none of it:
a wall of cards of different heights, a menu around a point, a row that leaves out what does not
fit. SwiftUI has `Layout` for them, Compose has `MeasurePolicy` and Android has `onLayout`. An app
of ours could only work the places out by itself and set them, one frame after the sizes were known.

There is a second use: a framework on top of Aratu may have rules of its own. Those of Starlight,
the engine of Lynx, are a flexbox that is not the one of CSS. Of 300 random trees, 64% have a box
elsewhere. Such rules have no place in Aratu itself.

What the engine is good at has to stay: a change goes up the tree only while the sizes keep changing
(ADR-0054), nothing is allocated for each node, and an app that does not use this pays nothing.

## Decision

**A node may have rules, an `Rc<dyn Arrange>`, which lay out its children** in the place of those of
flexbox: `Element::arrange(rules)`, with what it takes in `aratu::arrange`. The trait has two
functions to write. `size` returns the size of the element in some `Room`, and `place` puts the
children in the size that it got. They see only `Children`: what each one says of itself, and how
large it is in a room.

**A side of a `Room` is an `Extent`**: `Exact`, `AtMost`, `Least` or `Free`. What the parent gives
is not what the content made, also when it is as much: half of a height is of something only in the
first case. So `place` gets the room again, and not only the size.

**Rows, columns and rules go in one tree, in any order.** Flexbox asks a child with rules as it asks
a text, and rules ask a child in flexbox by the same functions. All ends on whole pixels (ADR-0080):
a place in points is rounded once, half a pixel up.

**The last two answers of a node are kept, and one is good for other rooms too:**

| Known     | Asked                       | It is the same if                              |
| --------- | --------------------------- | ---------------------------------------------- |
| `AtMost`  | `AtMost` less, but enough   | always, or for a height if no width follows it |
| `Free`    | `AtMost` enough             | the same, and the rules say `wraps_content`    |
| not given | `Exact`, as much as it took | the rules say `is_same_if_given` for the axis  |
| a height  | only the width, at another  | the rules say `is_as_wide_at_any_height`       |

A width follows a height in a column that wraps, or in rules for a square. Where there is one,
however deep, `Inside` says so, and flexbox around it asks for the width again at each height.

What a node relied on is kept with its answers. When that is not true any more, as after a fraction
came to be somewhere in it, the node counts as changed. `Inside` tells rules what there is in an
element without looking for it. The marks climb from what is put or styled anew, and are never taken
back.

**Rules may leave a note on each child**, four numbers from `size` to `place`, so that `place` does
not work out all of it again. The engine sees to it that the notes are the ones of the right room.

**What a child says of its own size holds in `Children::size`**, with its limits and its ratio.
`content_size` and `place_in` are for rules that read the style themselves.

**Rules may measure and place at once** (version 1.1). `Arrange::lay_out` does what `size` and
`place` do, for rules that find out both by the same work, and `Children::lay_out` asks for the size
of a child that is likely to be placed in that room. What is in the child is laid out along with it,
and to place it then only moves it, if it got the size that it took but for the rounding. The parts of
an answer can be asked for alone: `content_width` for who needs no height, and `measure` for a text
without its padding.

**Rooms, sizes and children go in registers** (version 1.1). A `Room` is two numbers, below zero
where they are the most and not what is given, and a `Size` is two more. A `Child` is one: rules go
from the `first` to the one `after`, and no list of them is made. So it is for the rules to
`leave_out` the children that they do not place.

## Alternatives Considered

- **Rooms as two `enum`s, and sizes as `[f32; 2]`**, as in version 1.0. A room was written in parts
  and copied whole right after, for which the processor waits, and an array of two floats is returned
  in a register for integers. The page below took 177 cycles a box to lay out and not 136.
- **A list of the children for each question**, as in version 1.0, by which the engine knew what
  rules had not placed. The page took 260 cycles a box and not 248.
- **A place for each child from the app, one frame later.** The children would flash where they were
  before, and a list could not know its height.
- **Rules that return the places from `size`.** One call and not two, but the places would have to
  be kept for each room that was asked.
- **A generic engine, `Tree<Rules>`.** The calls would be direct. Every crate above would carry the
  parameter, and two kinds of rules could not be in one tree.
- **To keep no answers of nodes with rules.** The rules could then do as they like. The page below
  takes 905 cycles a box and not 323, and one text that changes in it 7.8 million and not 155,000.
- **To take it that rules wrap their content.** The first rules that we wrote as an app would, a
  wall that is as wide as its room, were wrong with it. So the default is `false`.

## Consequences

- Flexbox costs no more. On a MacBook M4, a page of 1,000 rows and 7,001 boxes takes 232 cycles a
  box to build and lay out where it took 249, and one text that changes in it 117,000, as before.
  The texts are measured through a table of functions now, so that the rules need no generic
  parameter. A node has 92 bytes, as before.
- A page as large by the rules of Starlight takes 125 cycles a box to lay out, where it took 361
  with version 1.0 and 112 in flexbox, and 2,760 in Starlight itself.
- A node with rules has 80 bytes more, and in a tree with any, each node has 24 more for the notes.
- Rules have to see to all of their children. One that they neither place nor leave out stays where
  it was.
- Rules that are wrong about what they say are laid out wrong after some changes, and right again in
  a new tree. The random tests of the engine have rules to copy: `tests/arranged/line.rs`.
- A child that rules put over another has to be `absolute`, for the order in which it is painted.
- A text of flexbox with a greatest width is as wide as that in a room without end, and as its
  longest line in any other. So no answer goes from the one to the other where there is such a text.

Rows and columns written as rules have the places of flexbox in 20,000 random trees. After 12 rounds
of random changes a tree is as a new one without kept answers: 3.6 million trees were tried once,
and 16,000 are with each test. 6,000 random stories of nodes, one in six of them with rules, look as
what is described at once.

## Prior Art

- [`Layout`](https://developer.apple.com/documentation/swiftui/layout) in SwiftUI: one function for
  the size, and one that puts the children.
- [`MeasurePolicy`](https://developer.android.com/reference/kotlin/androidx/compose/ui/layout/MeasurePolicy)
  in Compose, and
  [`MeasureSpec`](https://developer.android.com/reference/android/view/View.MeasureSpec) of Android,
  with its `EXACTLY`, `AT_MOST` and `UNSPECIFIED`.

## References

- [ADR-0054](adr-0054-a-layout-engine-in-columns.md),
  [ADR-0080](adr-0080-layout-in-whole-pixels.md)
- `crates/aratu-layout/src/arrange.rs`, `crates/aratu-layout/src/flow/arranged.rs`,
  `crates/aratu-layout/src/rules.rs`
- `crates/aratu-layout/src/tests/arranged/`, `crates/aratu-ui/src/tests/arrange.rs`
