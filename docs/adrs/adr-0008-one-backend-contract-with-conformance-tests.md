# ADR-0008: One Backend Contract, with Conformance Tests

**Status:** Accepted
**Date:** 2026-12-19
**Version:** 1.2

---

## Context

**Current Situation:**
ADR-0005 brought in a second GPU backend. Metal draws on the Apple platforms, wgpu on the others,
and both have to show the same screen.

**Problem:**
Two backends diverge in silence: one shader rounds differently, one uploads the whole column where
the other uploads one page. Without a single definition of what is "right", each fix would have to
be remembered twice.

---

## Decision

- **`aratu-render` depends on no GPU at all.** It holds the contract (`WindowRenderer`, `Viewport`,
  `SyncStats`), the conformance tests and, since version 1.2, the renderer itself (ADR-0060).
- **The tests are generic over a `Stage`:** open an offscreen target, sync a scene, read the pixels
  back. The `conformance_tests!` macro declares one `#[test]` per case for the backend that invokes
  it.
- **Each case checks exact pixels and uploaded bytes.** Every backend has to upload the same number
  of bytes for the same change. A layer's place takes none, for it goes along with its draws.
- **The shell picks the backend at run time** (`Backend::Auto`, `Metal`, `Wgpu`), which makes it
  possible to compare the two in the same binary (`--backend`).

Twelve cases today, eight for quads and four for glyphs, passing on both backends.

---

## Alternatives Considered

- **Tests copied into each backend.** That is how it started; the second copy would already have
  diverged at the first change of expectation.
- **Reference images in files.** They cover more area per test, but break at every antialiasing
  change and say nothing about uploaded bytes. They are good for whole screens, later on.
- **A single backend, with the other derived by shader translation.** wgpu already does that, and it
  is what we moved away from in ADR-0005.

---

## Consequences

**Positive:**

- A new backend (direct Vulkan, for example) starts out with the list of what it has to pass
- The byte count becomes part of the definition of correct, not an optional optimization

**Negative:**

- **Dynamic dispatch per frame** (`Box<dyn WindowRenderer>`): five indirect calls, a cost that does
  not show up in the measurement.
- **The cases use pure colors and edges on whole pixels**, so that the comparison is exact. They do
  not catch an antialiasing difference between the backends.

---

## Prior Art

- [WebGPU Conformance Test Suite](https://github.com/gpuweb/cts): one suite that every
  implementation runs, in place of tests of its own.

---

## References

- `crates/aratu-render/`, `crates/aratu-metal/tests/quads.rs`, `crates/aratu-wgpu/tests/quads.rs`
- ADR-0004, ADR-0005
