# ADR-0123: A frame is counted, and not timed

**Status:** Accepted
**Date:** 2026-12-26
**Version:** 1.0

---

## Context

Nobody sees from a green test that a change made a screen dearer: the tests pass, and on the Mac it
is as smooth as before. A phone that is cheap shows it, weeks later. The framework
counts its own work in instructions (`docs/contributing/performance.md`), which an app cannot: that
needs rights that a test does not have, and an app in development is not optimized.

Time says little in a test. It depends on the computer and on what else that does, and a limit that
never fails by chance is one that lets much through.

## Decision

**A build for development counts what each frame makes:** the elements that were described, the
texts that were laid out, and the closures that ran. These are what an app decides about, and most
of what a frame costs: about 3,000 instructions for an element, 4,000 for a text and 1,000 for a
closure, on an M4. The counts are the same in each run and on each computer.

**A test asks for the frame that had the most to do**, `app.heaviest_frame()`, since it last asked.
It is a value with numbers to compare, and prints with the lines that made the most elements:

```text
1012 elements, 1001 texts, 0 closures; elements were made at src/list.rs:40:23 (1000), src/list.rs:36:9 (1)
```

**A line that makes 1,000 elements for one frame is told**, once, in the terminal of `aratu run` and
in a test that fails. It says what to write in its place.

## Alternatives Considered

- **A limit of time**, as 8 ms. It fails on a busy computer and passes on a fast one.
- **Bytes, layers and draw calls**, the first idea of the roadmap. They are what the renderer makes
  of a screen, and differ by how a system draws. Nothing in them leads to a line of the app.
- **Limits that come with the framework.** A first screen may well make 300 elements, and one that
  opens on a tablet 1,000. The test of an app knows what its screen is for.
- **Counting in every build.** It would cost each app for what only a test asks.

## Consequences

- What an app does by itself in a closure is not seen, however long it takes. Nor is a canvas that
  is painted anew in each frame, a large image, or what the compositor has to blend.
- A test that runs with `--release` gets zeros, and a limit in it holds without a word.
- Which frame had the most to do goes by the three weights above, which were taken on one computer.

## Prior Art

- [Measuring and Reducing CPU Usage in SQLite](https://www.sqlite.org/cpu.html): what the program
  does is counted, since the count is the same in each run and the time is not.

## References

- ADR-0118 (agents), ADR-0121 (what a test can do), ADR-0012 (`list`)
- Phase 15 of `docs/ROADMAP.md`
