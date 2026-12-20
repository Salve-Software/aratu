# ADR-0015: Measuring edits to mounted rows

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.0

---

## Context

The scrolling benchmark reuses visible rows. It cannot tell us what keyed children cost when a
screen creates, moves or discards them. A percentile over the entire run also hides which edit
paid for a slow frame.

## Decision

Keep every row mounted. Time one edit per twelve display ticks after twelve initial ticks. Record
each operation separately. Use the preceding frame's work on Aratu and a late run loop observer
on AppKit. Check the number of samples before reporting. Give each Rust label a scope so removing
a row also frees its signal. Use the same driver and scroll view for both Swift implementations.

## Alternatives Considered

- A reusable table measures a different workload, already covered by the list scenario.
- Timing the mutation alone omits deferred work such as layout.
- Measuring only text fields misses the cost of using layers directly.

## Consequences

The external meter covers the entire process. The internal clocks have different endpoints, so
their ratios cannot establish a speedup in time to display. The scenario also pays for offscreen
objects a virtualized list would avoid. Use it to locate expensive edits and measure changes
within an arm.

## References

- ADR-0012, ADR-0013, ADR-0016, ADR-0017
- [macOS results and protocol](../benchmarks/2026-12-20-macos-rows.md)
