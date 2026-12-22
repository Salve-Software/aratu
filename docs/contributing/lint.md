# Lint and formatting

```sh
cargo fmt
cargo clippy --workspace --all-targets -- -D warnings
```

**Goal: zero errors and zero warnings.** Accumulated warnings become noise, and the next real error
goes unnoticed.

## rustfmt decides the style

There is no `rustfmt.toml`. The rustfmt default is the style of the whole community, and arguing
about line width makes no frame faster. Do not format by hand: write, then run `cargo fmt`.

## Project lints

They live in `[workspace.lints]` in the root `Cargo.toml`, and **every crate inherits them** with
`[lints] workspace = true`. No crate has a lint table of its own.

- **`unsafe_code = "deny"`.** Only the crates that call a system have `unsafe`, and they say so once,
  at the top of `lib.rs`: `#![expect(unsafe_code, reason = "Vulkan is a C API")]`. They are
  `aratu-metal` (ADR-0005), `aratu-android` (ADR-0030), `aratu-vulkan` (ADR-0039) and `aratu-web`.
  `aratu-fonts` expects it on the one function that maps a file (ADR-0059). Another crate that needs
  it records the reason in an ADR.
- **`undocumented_unsafe_blocks = "deny"`** and `unsafe_op_in_unsafe_fn = "deny"`: every block has
  its `// SAFETY:` (`comments.md`).
- **`unreachable_pub`.** What nobody outside the crate can reach is not `pub`.

## Suppressing a lint

Only with `#[expect(lint_name, reason = "...")]`, in the smallest possible scope. A bare `#[allow]`
is not accepted: it stays there after the reason is gone, while `expect` warns when it is no longer
needed.

## When changing lints

- A new lint needs a reason. If it is a matter of taste, it belongs to rustfmt.
- Mass formatting goes in its own commit (`style:`), never together with a logic change.
- Fix what clippy flags instead of silencing it. It almost always points to the idiomatic way.
