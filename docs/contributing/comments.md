# Comments

**Only doc comments (`///` and `//!`), one line each. `//` comments inside the code are forbidden.**

This is not a preference, nor "use sparingly": it is a rule. If you are thinking "but this one is
important", the answer is still no: it belongs in the commit message or in an ADR.

Comments are in **English**, like everything else in the repository: identifiers, file names,
strings, docs, ADRs, rules, benchmark reports, script output and commit messages.

## Where a doc comment may go

**Only above a declaration**, and the list is closed:

- crate or module: `//!`, one line, at the top of the file
- struct, enum, trait and type alias
- function and method
- constant and static

It says what **that** thing is or where the value came from. Most items need none: if the name and
the types already say it, write nothing.

```rust
/// Slots per dirty page: changing one quad re-uploads at most one page (1 KiB of rects).
pub const PAGE_SLOTS: usize = 64;
```

**Paragraph blocks are forbidden**, doc comments included. One line or nothing. No lists, no
`# Examples` section, no `# Panics`.

## Doc comments in the middle of the code are forbidden

Outside that list, there is no valid case. Nothing inside a function, between two lines of a block,
or at the end of a line. This applies to **struct fields** and **enum variants**: the doc goes above
the type, not above the field.

```rust
// ❌ above the field
pub struct Viewport {
    /// How many physical pixels make up one logical pixel.
    pub scale: f32,
}

// ❌ inside the function
pub fn sync(&mut self, scene: &mut Scene) {
    // the viewport is part of every layer's uniform
    let rewrite = self.viewport != Some(viewport);
}

// ✅ above what is being declared, and nothing else
/// Drawing area in physical pixels; `scale` is how many of them make up one logical pixel.
pub struct Viewport {
    pub scale: f32,
}
```

Shaders follow the same rule: one line at the top of the `.wgsl` file, nothing inside.

Tests have no comments. The test name says what it proves, and the `assert!` message says what that
point checks.

## What is not a comment

- `// SAFETY:` before an `unsafe` block. It is a mandatory community convention, and clippy enforces
  it (`undocumented_unsafe_blocks`).
- Attribute with a reason:
  `#[expect(clippy::too_many_arguments, reason = "mirrors the wgpu call")]`. A suppression without a
  `reason` is not accepted.
- `assert!` and `expect("...")` messages. They are strings, and in English.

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

## A name instead of a comment

Before explaining, rename.

```rust
// ❌
// avoids re-uploading everything when only one quad changed
let pages = Vec::new();

// ✅
let dirty_pages = DirtyPages::default();
```
