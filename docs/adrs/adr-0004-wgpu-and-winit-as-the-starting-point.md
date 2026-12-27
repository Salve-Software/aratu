# ADR-0004: wgpu and winit as the Starting Point

**Status:** Accepted
**Date:** 2026-12-19
**Version:** 1.2

---

## Context

**Problem:**
To measure against native, Aratu first has to draw on macOS, iOS and Android. Writing Metal, Vulkan
and three platform shells by hand would delay the first number by weeks.

**Requirements:**

- First pixel on macOS, iOS and Android with one codebase
- Be able to swap the GPU layer and the platform layer later, without rewriting the rest

---

## Decision

- **wgpu 31** for the GPU (Metal on iOS and macOS, Vulkan on Android), confined to the
  `aratu-render` crate.
- **winit 0.30** for window, input and event loop, confined to the `aratu-shell` crate.

Both are a starting point. Each one goes when a benchmark shows that it is the bottleneck. wgpu has
gone from Apple platforms (ADR-0005) and from Android (ADR-0039), and winit from both phones
(ADR-0011, ADR-0033) and from macOS (ADR-0055); they remain on Linux and Windows.

Measured on 2026-12-19 (MacBook M4, `--release`, `rects --auto --frames 600`, 100,000 quads, 2 draw
calls, 48 bytes uploaded per frame):

| Frame stage     | Mean   |
| --------------- | ------ |
| update (app)    | 16 µs  |
| upload          | 97 µs  |
| encode + submit | 240 µs |
| present         | 28 µs  |

The frame does almost nothing and still costs about 400 µs of CPU. That floor is wgpu's: validation,
a staging buffer per write and command translation.

---

## Alternatives Considered

- **Direct Metal and Vulkan from the start.** That is where the floor goes away, and it is the
  likely destination of the hot path. Rejected for now because it doubles the work before there is a
  benchmark to say whether it is worth it.
- **wgpu-hal.** The layer underneath wgpu, with no validation. Unstable API between versions and
  `unsafe` on every call. A candidate for the first swap.
- **Shells of our own with `objc2` and `android-activity`.** Needed to read touch at the last
  instant and for keyboard and accessibility. They are left for phase 8, and earlier than that if
  touch latency is measured as a loss.

---

## Consequences

**Positive:**

- From zero to 100,000 quads at 120 Hz, with pixel tests, in a day
- The same codebase runs on macOS, iOS and Android

**Negative:**

- **A per-frame CPU floor higher than necessary.** No mitigation until the swap; the shell's report
  shows the stage so that the swap can be measured.
- **No control over the instant at which input is read.** winit delivers the events between frames.
- **`get_current_texture` blocks the main thread** waiting for vsync.
- **The binary carries backends and validation that the app does not use.** Size to be measured.

---

## Prior Art

- [wgpu](https://github.com/gfx-rs/wgpu) and [winit](https://github.com/rust-windowing/winit), on
  which the first version stood.

---

## References

- `crates/aratu-render/src/gpu.rs`, `crates/aratu-shell/src/lib.rs`
- `docs/benchmarks/2026-12-19-macos-rects.md`
