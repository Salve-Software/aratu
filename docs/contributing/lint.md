# Checks, lints and formatting

```sh
sh scripts/check.sh               # everything: format, structure, lints on each platform, tests
sh scripts/check.sh --lint        # everything but the tests
sh scripts/check.sh test-crates   # a part of it, as the CI runs them side by side: the script lists them
```

**Run it before each commit that touches code.** The goal is zero errors and zero warnings, on
macOS, iOS and Android.

| Step                      | What it refuses                                                     |
| ------------------------- | ------------------------------------------------------------------- |
| `cargo fmt --check`       | anything that rustfmt would change; there is no `rustfmt.toml`      |
| `scripts/check_source.py` | what breaks `structure.md` and `comments.md` and clippy cannot see  |
| `cargo clippy`            | the lints below, for each platform, as most `unsafe` code is in one |
| `scripts/check_java.sh`   | Java with a warning, or with a method of the JDK that Android lacks |
| `cargo test`              | see `tests.md`                                                      |

## Lints

They are in `[workspace.lints]` in the root `Cargo.toml`, and **every crate inherits them** with
`[lints] workspace = true`. No crate has lints of its own.

- **`clippy::pedantic`**, as in many projects of the community. The ones that are off are listed in
  `Cargo.toml` with the reason. Turn another one off there, and only if it flags correct code more
  often than wrong code.
- **`unsafe_code = "deny"`.** The crates that call a system expect it once, at the top of `lib.rs`:
  `#![expect(unsafe_code, reason = "Vulkan is a C API")]`. They are `aratu-metal` (ADR-0005),
  `aratu-android` (ADR-0030), `aratu-vulkan` (ADR-0039), `aratu-web`, those for the services of a
  phone (ADR-0069) and `aratu-media` (ADR-0134). `aratu-fonts` expects it on the function that maps
  a file (ADR-0059). Any other crate needs an ADR.
- **`undocumented_unsafe_blocks` and `unsafe_op_in_unsafe_fn`** are denied: each block has its
  `// SAFETY:` (`comments.md`).
- **`unreachable_pub`**: what another crate cannot reach is not `pub`.

## Suppressing a lint

Only with `#[expect(lint_name, reason = "...")]`, in the smallest scope. `#[allow]` stays after its
reason is gone; `expect` warns when it is no longer needed.

Mass changes, such as a new lint, go in a commit of their own (`style:`).
