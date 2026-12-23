# ADR-0074: Signals for other languages, without their values

**Status:** Accepted
**Date:** 2026-12-23
**Version:** 1.0

---

## Context

The graph of signals (ADR-0006) knows nothing of elements, and other frameworks need one: a layer
over React Native in C++, or a UI in another language that runs on the same scene. Rust cannot be
called from them, and a C interface has to say what a value is.

## Decision

**`aratu-reactive-c` has no values.** A signal of its interface is only something that can be read
and that can change. The language keeps the value where it wants, calls `aratu_signal_read` where
it reads it, and `aratu_signal_changed` after it wrote it. A derived value is a function that
computes and keeps it, and tells whether it is another one.

**Functions with a state, and not pairs of calls.** `aratu_batch` and `aratu_scope_run` take a
function, so nobody forgets to end what was begun. An `aratu_function` has a `drop`, called once,
and a closure of C++ fits in one without a copy.

**Handles are the numbers of the nodes**, with their generation: one of a disposed node does
nothing, as in Rust. `Signal::id` and `from_id` give and take them, so a value of Rust and one of
another language can be in the same graph.

**The header is written by hand** and is its documentation. A program in C and one in C++ are
compiled against it and run by `cargo test`.

## Alternatives Considered

- **Values as numbers, texts and pointers in the interface.** Each type needs its own functions, and
  a text is copied on each side of the call.
- **Values as `void *` with functions to compare and to release them.** It is what a language with
  its own memory can do better by itself.
- **`cbindgen`.** It writes the declarations of 14 functions, and not what they are for.

## Consequences

A read costs a call through C. The value is not behind it, so a language that has read it once can
keep it until its function runs again.

A panic inside of the library ends the process, as does an exception that leaves a function that it
calls.

Each thread has its graph, as in Rust. A framework that has values on several threads has to send
them.

## References

- [ADR-0006](adr-0006-fine-grained-signals-instead-of-tree-diffing.md)
- `crates/aratu-reactive-c/include/aratu_reactive.h`, `crates/aratu-reactive-c/tests/greeting.cpp`
