# How we write Rust

The way the community's large projects write it today (rust-analyzer, Bevy, Zed, wgpu, ruff).

## Workspace

- **One workspace, crates in `crates/`, no nesting.** Names carry the `aratu-` prefix.
- **Dependencies go in one direction only.** A crate never imports one above it (`architecture.md`
  has the map).
- **Dependency versions live in the root**, in `[workspace.dependencies]`. The crate declares
  `name.workspace = true`.
- **`Cargo.lock` is committed.**
- **A new dependency needs a reason**, and is preferably one the community already uses. Every extra
  crate costs compile time and binary size.

## Modules and public API

- **`lib.rs` is the facade:** it declares private modules and re-exports with `pub use`. Users of
  the crate never write the path of an internal module.
- **One concept per file, small files, narrow visibility:** the limits are in `structure.md`.
- **An ID is a newtype**, never a bare `u32`: `LayerId`, `QuadId`.
- **Names follow the API Guidelines:** getters without `get_`, constructors `new` and `with_*`,
  conversions `as_`, `to_` and `into_`, types in `UpperCamelCase`, the rest in `snake_case`.
- **Names use the vocabulary of the field**, never a metaphor. Whoever knows UIKit, Android or a
  browser must recognize them: `DragTarget`, not `Follower`; `begin_drag`, not `drag_from`;
  `can_scroll`, not `gives`; `stop_coasting`, not `catch`.
- **Derive what fits:** `Debug` always; `Clone`, `Copy`, `PartialEq`, `Default` when they make
  sense.

## Idioms

The code must look like any other Rust code. What reads as clever costs the next reader.

- **`if` for a boolean**, never `match flag { true => .., false => .. }` nor `match () { () if .. }`.
- **One assignment per statement.** `(self.goal, self.upstream) = (None, false)` is two statements.
- **A new name for a new value.** Do not shadow a variable three times to avoid naming the steps.
- **Early return** with `let .. else` and `?` instead of nesting.
- **Iterator chains up to what fits in one reading**; past that, a loop or a named closure.
- **An `enum` instead of a `bool` parameter** when the call does not say what `true` means.

## Errors

- **One error enum per crate, with `thiserror`.** Variants wrap the source error with `#[from]`;
  propagate with `?`.
- **`unwrap()` only in tests.** In library code, `expect("reason")` only for an invariant the code
  itself guarantees.
- **Error messages in English, lowercase, no trailing period.**
- **`Option` for expected absence** (`layer.rect(id)` of a removed quad), `Result` for failure.
- **Nothing is ignored without a word.** What an app asks for and cannot have ends a debug build with
  the line of the app and what to do instead (`element/parts.rs`), and does nothing in a release.

## Data

- **Columns instead of objects.** One `Vec` per field, indexed by slot, instead of a `Vec<Struct>`
  with hot and cold fields mixed.
- **Index instead of reference.** No `Rc<RefCell<T>>` to link elements.
- **What goes to the GPU is `Pod`** (`bytemuck`), with `#[repr(C)]` and no implicit padding.
- **Explicit numeric conversion:** `u64::from(x)` when it is lossless; `as` only when truncating is
  the intent.

## `unsafe`

Forbidden in the workspace (`lint.md`). When it is unavoidable: its own crate or module, as small as
possible, with `// SAFETY:` on every block and tests running under Miri.

## Edition and toolchain

Edition 2024, stable Rust. Flatten nested conditions with `let` chains in `if`
(`if let Some(a) = x && let Some(b) = y`).
