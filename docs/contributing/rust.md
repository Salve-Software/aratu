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
- **One concept per file.** No `mod.rs`: `layer.rs`, and `layer/` if it needs children.
- **Private by default.** `pub(crate)` before `pub`. Every public item is a promise.
- **An ID is a newtype**, never a bare `u32`: `LayerId`, `QuadId`.
- **Names follow the API Guidelines:** getters without `get_`, constructors `new` and `with_*`,
  conversions `as_`, `to_` and `into_`, types in `UpperCamelCase`, the rest in `snake_case`.
- **Derive what fits:** `Debug` always; `Clone`, `Copy`, `PartialEq`, `Default` when they make
  sense.

## Errors

- **One error enum per crate, with `thiserror`.** Variants wrap the source error with `#[from]`;
  propagate with `?`.
- **`unwrap()` only in tests.** In library code, `expect("reason")` only for an invariant the code
  itself guarantees.
- **Error messages in English, lowercase, no trailing period.**
- **`Option` for expected absence** (`layer.rect(id)` of a removed quad), `Result` for failure.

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
