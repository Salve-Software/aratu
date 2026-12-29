# ADR-0001: Rust from Engine to App, with No Scripting Layer

**Status:** Accepted
**Date:** 2026-12-19
**Version:** 1.0

---

## Context

**Current Situation:**
Aratu starts out with a single goal: beating native (UIKit, SwiftUI, Views, Compose) in public
benchmarks. Today's cross-platform frameworks pay a fixed cost for the language of the app: React
Native interprets bytecode in Hermes, and Flutter runs Dart with a garbage collector.

**Problem:**
Choosing which language the engine is written in and, more importantly, which language **whoever
uses the framework** writes the app in.

**Requirements:**

- No interpreter, JIT or garbage collector in the process
- Several threads sharing the scene with no data race
- Run on iOS and Android from the same codebase

---

## Decision

Rust for the engine **and** for the app code. App and framework compile together, into a single
binary of ARM64 machine code.

---

## Alternatives Considered

- **TypeScript in the app, engine in Rust or C++** (the model of React Native and One). Rejected:
  the app logic goes back to being interpreted or to depending on a runtime, and the boundary
  between the two languages becomes a per-call cost. It was ruled out on the performance criterion,
  not because of a technical obstacle.
- **C++.** Same speed and more mature graphics libraries (Skia, HarfBuzz), but the compiler does not
  stop a data race or the use of freed memory, and the architecture depends on several threads
  touching the same scene.
- **Zig.** Same speed and fast compilation, but still before 1.0 and with few GPU and text
  libraries.
- **Native Swift and Kotlin.** They are the opponent in the benchmark, and they require two
  codebases.

---

## Consequences

**Positive:**

- The compiler optimizes app and framework as one thing, with inlining between the two
- Fearless parallelism: code with a data race does not compile
- No GC pause and no bridge cost

**Negative:**

- Rust is hard to learn, and UI code fights the borrow checker. Mitigation: elements and signals are
  IDs in columns, not references.
- Slow compilation. Hot reload does not come for free and goes on the roadmap (phase 10).
- Compiled code cannot be updated via OTA: Apple and Google forbid downloading executable code.
  Aratu's OTA updates data, not logic (phase 9).
- Fewer people know Rust than TypeScript, which limits adoption.

---

## Prior Art

- [Leveraging Rust and the GPU to render user interfaces at 120
  FPS](https://zed.dev/blog/videogame), by Zed: an editor, and the framework of its interface, both
  in Rust. It is the same choice, for the desktop.

---

## References

- `docs/ROADMAP.md`
- `docs/contributing/performance.md`
