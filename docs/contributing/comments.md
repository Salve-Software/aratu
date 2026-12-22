# Comments

**Few, short and in plain English.** The code says what it does; a comment is for what the code
cannot say. There are three kinds, and anything else is deleted:

| Kind         | Where                                      | What it says                                       |
| ------------ | ------------------------------------------ | -------------------------------------------------- |
| `///`        | above a `pub` item that another crate uses | what a caller cannot see in the name and the types |
| `// SAFETY:` | above every `unsafe` block                 | why the call is sound                              |
| `//`         | above a declaration, rarely                | a why: a system's bug, where a number comes from   |

Nothing inside a function but `// SAFETY:`. Nothing on struct fields or enum variants. Nothing in
tests: their names and their `assert!` messages say it. The same goes for Java, WGSL, shell and
Python; in Java, one `/** */` above the class says what the file is for. `scripts/check_source.py`
refuses the rest (`lint.md`).

## No `///` on private items

`///` is documentation, and nobody reads the documentation of a private function. `pub(crate)` and
`pub(super)` are private too. If the item cannot be understood without the comment, the name is
wrong: rename it, and delete the comment.

```rust
// ❌ the comment does the work of the name
/// Whether a pointer that went down at one point is past the slop at another.
fn strays(from: [f32; 2], to: [f32; 2]) -> bool

// ✅
fn exceeds_slop(from: [f32; 2], to: [f32; 2]) -> bool
```

## `///` on public items

- One line. A second one only when a caller would misuse the item without it.
- None when the name and the types are enough, as in `pub fn len(&self) -> usize`.
- No lists, no `# Errors`, no `# Panics`. An example in a code block only on what every app calls, in
  the `aratu` crate.
- `//!` at the top of every `lib.rs`, one line; in another module only when the file name does not
  say what is in it.

## `// SAFETY:`

Mandatory, and clippy enforces it (`undocumented_unsafe_blocks`). It gives the reason and does not
describe the call. One line whenever it fits.

```rust
// ❌
// SAFETY: a null argument vector with a count of zero is accepted, and the delegate
// class was registered by `AppDelegate::class()` above.

// ✅
// SAFETY: `argv` may be null when `argc` is 0, and `AppDelegate` is registered above.
```

## Plain English

Comments, names, messages and docs use the words the field already has (layout, focus, hit test,
gesture, fling, viewport), written as in the documentation of the standard library, Apple or Android:
a verb first, short, literal. No metaphors, no riddles.

| ❌                                                                   | ✅                              |
| -------------------------------------------------------------------- | ------------------------------- |
| "Has the keyboard come or go, led by the app if the system lets it." | "Shows or hides the keyboard."  |
| "What another shows in a layer, over all that is the layer's own."   | "A native view inside a layer." |
| "Goes over only the lines in which `text` is not `old`."             | "Lays out the changed lines."   |

Everything in the repository is in English: identifiers, file names, strings, docs, ADRs, reports,
script output and commit messages.

## Where the context goes

| What it is                            | Where it goes                                 |
| ------------------------------------- | --------------------------------------------- |
| Why the code is the way it is         | commit message                                |
| Decision with a discarded alternative | `docs/adrs/`                                  |
| Project-wide convention               | `docs/contributing/`                          |
| GPU, driver or platform pitfall       | ADR, and the test that catches the regression |
| Measured number                       | `docs/benchmarks/`                            |

**A test is worth more than a comment.** If removing a line breaks something, write the test that
fails.
