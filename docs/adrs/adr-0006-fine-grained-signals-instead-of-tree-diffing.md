# ADR-0006: Fine-Grained Signals Instead of Tree Diffing

**Status:** Accepted
**Date:** 2026-12-19
**Version:** 1.5

---

## Context

**Problem:**
React, SwiftUI and Compose respond to a state change by running the component function again and
comparing the new tree with the old one. The cost of a change grows with the size of the component,
not with the size of the change. Aratu needs the opposite, for the same reason as ADR-0002.

**Requirements:**

- Changing a value runs only the code that read that value
- An effect never sees half-updated state (two values derived from the same origin, one new and one
  old)
- Copyable handles, so that UI closures do not fight the borrow checker
- No `unsafe`

---

## Decision

`aratu-reactive`: signals, memos and effects with automatic dependency tracking.

- **The component function runs once**, on mount. A reactive property is a closure, which becomes an
  effect bound to that element (`aratu-ui`).
- **Two-phase propagation.** A write marks the direct dependents as dirty and the others as "check";
  each effect, before running, updates the memos it depends on and only runs if one of them changed
  value. It is the Reactively algorithm.
- **A handle is index plus generation** in a per-thread arena. `Signal<T>` is `Copy`.
- **A dependency is an edge in a second arena**, attached to two linked lists: that of the node that
  read and that of the node that was read. When it runs again, the node walks the old list in step
  with its reads: a read equal to the one from the previous run keeps the edge, and only what
  changed is linked or unlinked. Reading costs O(1), and so does unlinking an edge.
- **Owner.** Everything created inside an effect or a `scope` dies when it runs again or is
  disposed.
- **Contexts** (version 1.2). `provide` leaves a value, by its type, in the scope or effect that is
  running; `context` finds the nearest one, going out from owner to owner. It is a lookup and not a
  dependency: a value that changes is a signal that was provided.
- **A node takes 64 bytes** (version 1.3), so an effect that runs is in one line of the cache. Who
  owns whom is in a second column: each node knows its owner and its neighbors in the list of what
  that owner created, which makes and ends a node with no allocation for the list. A memo writes
  its value in the place of the last one, as `set` does.
- **Memos are asked in one go** (version 1.5). Which nodes are being checked, and how far each has
  come through its sources, is a list in the graph. When a memo has run, the graph goes on from there
  before it is let go of. An effect whose memo says the same borrows the graph 4 times, and 11 when each
  source was asked by a function that called itself. A change that no memo reads does not use the list.
- **`set` compares** and notifies no one if the value is the same; `update` always notifies.
- **A change after the end does nothing** (version 1.4). A task that waits for a server goes on after
  its screen was closed, and then writes to signals of that screen. Nobody is there to see it, so
  it is not an error, as React decided in its version 18. Reading is one, for there is no value to
  give. The panic says so, with the line of the app in development.

The tests in `crates/aratu-reactive/src/tests.rs` lock in each rule: the diamond runs the effect
once, the memo that does not change value does not wake whoever depends on it, the dependency
follows the branch of the `if` that actually ran.

---

## Alternatives Considered

- **Virtual tree diffing.** More people know it, and it does not require care about what is
  reactive. Rejected because of the cost per change, which is what the project targets.
- **An explicit runtime passed as a parameter**, instead of one per thread. It can be tested with
  more isolation, but every `signal(0)` and every `get()` would carry the parameter. Since cargo
  runs each test on its own thread, the isolation already exists.
- **One `Vec` of sources and one of subscribers per node.** That was the first version. Each read
  searched for the source in the list, and each run undid and redid all the subscriptions. In
  `tiles` with 1,800 tiles, where one memo reads all of them, the update stage took 1.41 ms per
  frame; with the edges, 0.25 ms (MacBook M4, `--release`).
- **A `selector`**, for "is this the row that is selected?" asked by each row. It would know its readers
  by the key that they ask for, and tell only those of the old and of the new one. With a memo in each
  row all are asked, at 694 instructions (850 before version 1.5) for a row, though two change. But a
  `list` mounts the rows in sight, some twenty, so that is 14,000 instructions. A thousand rows in an
  `each` are 0.7 million: 0.04 ms on this Mac, and less than a tenth of a frame of a phone ten times
  slower. That is not worth one more name to know, and a map of 40 bytes for each reader.
- **Columns typed by `T`** in place of one `Rc<dyn Any>` per value. It removes one allocation per
  signal and leaves the values contiguous, at the cost of a lookup by type on every read. Left for
  when a profile shows signals on the hot path.

---

## Consequences

**Positive:**

- In the `tiles` example, flipping a tile runs one closure and re-uploads one quad
- The Rust compiler stays out of the conversation: closures capture `Copy` handles
- A read takes 93 instructions, an effect with one read 329, one over a memo 1,193, and a row with a
  signal, a memo and four effects 7,859 to make and to end (MacBook M4, `--release`)

**Negative:**

- **One `Rc<dyn Any>` per value.** It goes against the "no per-element object" rule, for signals
  only. Accepted as long as they are hundreds, not millions.
- **Reading a signal outside a closure creates no dependency**, and the error is silent: the screen
  just does not update. Future mitigation: a lint or the `view!` macro.
- **The same source can appear twice in a node's list**, when the node reads it at two points
  separated by another read. It costs one extra edge and nothing in the semantics.
- **A single thread.** The runtime is `thread_local`; signals do not cross threads.
- **An effect that writes to a signal that it itself reads does not run again.** It is on purpose,
  to avoid entering a loop, and it can be surprising.

---

## Prior Art

- [Super Charging Fine-Grained Reactive
  Performance](https://dev.to/modderme123/super-charging-fine-grained-reactive-performance-47ph), by
  Milo: the algorithm of Reactively, which marks what is dirty and what is to be checked on the way
  down, and updates on the way up. It is the one used here.
- [Solid](https://github.com/solidjs/solid): a component whose function runs once, and properties
  that follow the signals they read.
- [The life cycle of a signal](https://book.leptos.dev/appendix_life_cycle.html), in the book of
  Leptos: signals that are `Copy`, as handles into an arena, and owners that dispose of what was
  made under them.
- [Signal Boosting](https://preactjs.com/blog/signal-boosting/), by Joachim Viide: each dependency
  as a node of two linked lists, which the next run takes again if it reads the same.

---

## References

- `crates/aratu-reactive/`, `crates/aratu-ui/src/host.rs`
- ADR-0002, ADR-0019, ADR-0021
