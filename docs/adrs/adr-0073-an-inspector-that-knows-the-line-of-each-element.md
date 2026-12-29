# ADR-0073: An inspector that knows the line of each element

**Status:** Accepted
**Date:** 2026-12-23
**Version:** 1.1, no feature of its own (2026-12-26)

---

## Context

Someone who changes a screen has to find which part of the code makes what they see, and why it has
that size. There is no tree of components at run time to look at: a component function runs once and
leaves elements (ADR-0006). The tools of the platforms see one view with pixels.

## Decision

**Each element keeps the line that made it.** The functions that make elements, and the conversions
of the components, have `#[track_caller]`. Rust passes the place of the call through all of them, so
`button("Save")` tells the line of the app and not one inside of the button.

**Only in development.** The place is kept in each build with debug assertions, where messages for
the app name the line too. Otherwise `Source` is a type without fields, and the linker drops the
places that nobody reads. The functions that look for elements are in every build of `aratu-ui`. An
app calls none of them, so the linker leaves them out of it.

**The inspector is an overlay made of elements**, in `aratu-dylib`. A tap goes to it and not to the
app. It draws the box of the innermost element at that point and its padding, and tells its kind,
its size, its position and the line. `aratu run` turns it on by the key `i`, and prints the line
that was chosen, which a terminal opens in the editor.

**The errors of a build are shown in the app**, over the version that still runs. The tool sends
what the compiler wrote, without colors, and the next version that builds takes it away.

## Alternatives Considered

- **A window of its own on the desktop, with the whole tree.** It shows more, and has to be looked
  at apart from the phone. The same messages can feed one later.
- **Keeping the name of each component.** A macro on each component function would have to give it.
  The line leads to it.
- **A backtrace for each element.** It tells every function in between, at some 10 µs for each.
- **A feature of `aratu-ui`**, as it was at first. The tests of an app need the same as the inspector
  (ADR-0124), and cargo compiles a crate anew for each set of features: `cargo build` after
  `cargo test` built `aratu-ui`, `aratu-components` and `aratu` twice.

## Consequences

An element in development takes 16 bytes more. In a build for release nothing changes.

An element that a loop makes, or `children` from an iterator, has the line of the closure that made
it. What a component makes inside has a line of the framework, and `Outer` goes to the one of the
app around it.

## Prior Art

- [RFC 2091](https://rust-lang.github.io/rfcs/2091-inline-semantic.html): `#[track_caller]`, made
  for the messages of `unwrap`.
- [Track widget creation](https://docs.flutter.dev/tools/devtools/inspector#track-widget-creation)
  in Flutter: an app in development that knows where in the code each widget is made.

## References

- [ADR-0006](adr-0006-fine-grained-signals-instead-of-tree-diffing.md),
  [ADR-0067](adr-0067-reloading-the-app-as-a-dynamic-library.md)
- `crates/aratu-ui/src/element/source.rs`, `crates/aratu-ui/src/host/inspector.rs`,
  `crates/aratu-dylib/src/inspector.rs`, `crates/aratu-dylib/src/problem.rs`
