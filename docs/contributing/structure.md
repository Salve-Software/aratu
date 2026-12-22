# Structure of the code

This repository once had files of more than 2,000 lines, a struct with a hundred fields and modules
that opened with a wall of re-exports. Undoing it took a day. These limits keep it from coming back.

## Files

- **At most 800 lines**, `.rs` and `.java`, tests included. Past 400, look for the second subject.
- **Split by subject, never by size.** Each file has one responsibility that its name states:
  `fields.rs` with `fields/{field, focus, marks, typing}.rs`. No `utils`, `helpers`, `part2` or
  `misc`.
- **Children go in a folder next to the module**: `gestures.rs` and `gestures/`. No `mod.rs`.
- **The same order in every file:** types, public functions, `impl` blocks, private functions, tests.
- Split before adding the feature that would take the file past the limit, not after.

## Functions

- **At most 100 lines** (`clippy::too_many_lines`), and most have fewer than 40.
- A function with stages is several functions. If a blank line separates two steps, name them.
- The same few lines a third time become a function or a constructor.

## Modules and visibility

- **`pub use` only in `lib.rs`**, for what users of the crate need. `lib.rs` has no logic.
- **No `pub(crate) use` inside a crate.** Call through the module, which says where things live.

  ```rust
  // ❌ host.rs
  pub(crate) use gestures::{drag_begin, drag_end, drag_move, pointer_down, pointer_up};

  // ✅ where it is used
  gestures::pointer_down(..)
  ```

- **The narrowest visibility that compiles:** private, `pub(super)`, `pub(crate)`, `pub`. No
  `pub(in path)`.
- **Imports in three groups:** `std`, other crates, this crate. No `use super::*` outside tests.

## Structs

- **No more than about 15 fields.** Group the rest by subject into structs of their own, each with
  its `Default`: `Host { nodes, boxes, labels, fields, pointers, .. }`.
- A struct literal stays in the module of the struct. Others call `new` or `with_*`.
- Values that always travel together are a struct, not five parameters.

## Java

- One class per file, `final` and package-private unless the system needs it public.
- Every `native` method is in `Native`; what native code calls is in `AratuActivity`, one line each.

## Moving code

- A commit that moves code changes no behavior, and a commit that changes behavior moves no code.
- One module per commit, each one compiling, with the tests of the crate run before and after.
- Measure before and after when the code runs in every frame (`performance.md`).
