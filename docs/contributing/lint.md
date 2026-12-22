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

They live in `[workspace.lints]` in the root `Cargo.toml`, and each crate inherits them with
`[lints] workspace = true`.

**`unsafe_code = "forbid"`.** Only the crates that call a system have `unsafe`: `aratu-metal`, for
Objective-C (ADR-0005), `aratu-android`, for the NDK and JNI (ADR-0030), and `aratu-vulkan`
(ADR-0039). Each sets `unsafe_op_in_unsafe_fn = "deny"` and
`clippy::undocumented_unsafe_blocks = "deny"` in its own `Cargo.toml`, and every block carries a
`// SAFETY:` comment. Another crate that needs `unsafe` does the same and records the reason in an
ADR. Two set `unsafe_code = "deny"` and expect it in one place alone: `aratu-fonts`, where it maps a
file (ADR-0059), and an example built for Android, on the `android_main` it exports for the
`NativeActivity` glue (ADR-0014).

## Suppressing a lint

Only with `#[expect(lint_name, reason = "...")]`, in the smallest possible scope. A bare `#[allow]`
is not accepted: it stays there after the reason is gone, while `expect` warns when it is no longer
needed.

## When changing lints

- A new lint needs a reason. If it is a matter of taste, it belongs to rustfmt.
- Mass formatting goes in its own commit (`style:`), never together with a logic change.
- Fix what clippy flags instead of silencing it. It almost always points to the idiomatic way.
