# ADR-0048: Frames in the systems' traces

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.0

---

## Context

What Aratu knew of its frames it measured itself: `FrameSample` times a frame's update, upload,
encode and present for the reports of `--auto` runs. What the system did around them, the
compositor, the input method, the driver and the app's other threads, is in the systems' own traces,
Perfetto on Android and Instruments on Apple systems, where Aratu's work showed only as time in
functions, for a profiler to sample, and not at all on the render thread's frames (ADR-0037).

## Decision

**A frame is told in parts.** `aratu_shell::trace::part(c"name")` begins a part of what the thread
does, which ends when it drops, and `within(c"name", work)` does some work as one. The session marks
`input` and `frame`, and in it `update`, `upload`, `encode` and `present`; the UI marks `layout`,
`place`, `light` and `bake` in its update; on Android the render thread marks `draw`, and in it
`render`, made of `acquire` and `record`, `show` and `gpu`. An app may mark its own. The names are C
strings that live as long as the program, so that nothing is made to tell one.

**On Android a part is a section of the app**, through `ATrace_beginSection` and
`ATrace_endSection`, while `ATrace_isEnabled` says the app is recorded: Perfetto, `atrace -a` or the
system's own tracing turn it on.

**On Apple systems a part is a signpost interval**, in the `PointsOfInterest` category of the
subsystem `dev.aratu`, which Instruments shows in its own track, when `ARATU_TRACE` is in the
environment: `xctrace record --env ARATU_TRACE=1`, or `SIMCTL_CHILD_ARATU_TRACE=1` on the simulator.
Signposts are recorded in memory whether a tool records or not, at some 200 ns each, and none of the
templates of `xctrace` turned on the `DynamicTracing` category, which is meant to be on only while a
tool records. Elsewhere a part does nothing.

## Alternatives Considered

- **The `tracing` crate**, with a layer per system. It brings spans with fields and subscribers to
  dispatch them, where a name and a thread are all the systems take.
- **Signposts always on.** About 0.4 µs a part, 6 µs a frame of 15 parts, against some 50 µs of
  the UI's own work in a frame of `examples/list` on the Mac.
- **`DynamicTracing`.** What the system means for this, but no recording of `xctrace` turned it
  on: Logging, Time Profiler with the `os_signpost` instrument, System Trace, Animation Hitches and
  SwiftUI, launched or attached.
- **The `ndk` crate's `Section`**, which makes a `CString` for each.

## Consequences

A part while nothing records costs 0.9 to 1.1 ns on an M4 and 2.9 ns on the Android 17 emulator, a
million in a loop (`time_parts_while_nothing_records`); asked for on the Mac, 370 to 415 ns.

`examples/list` recorded with the Logging template showed its 120 frames with their parts. The
inbox of `examples/mail`, thrown at 3,000 points a second and recorded with `atrace -a`, showed 14
frames of the UI thread and 123 of the render thread in 7 s. In those the render thread spent a
median of 11.3 ms waiting for an image of the emulator's swap chain and 0.21 ms recording what to
draw, the first thing a trace has shown of that thread.

There are no counters yet, and nothing of the Metal path's own threads.

## References

- [ADR-0034](adr-0034-animations-baked-into-the-scene.md),
  [ADR-0037](adr-0037-drawing-on-a-thread-apart-on-android.md)
- `crates/aratu-shell/src/trace.rs`, `crates/aratu-android/src/trace.rs`,
  `crates/aratu-metal/src/trace.rs`
