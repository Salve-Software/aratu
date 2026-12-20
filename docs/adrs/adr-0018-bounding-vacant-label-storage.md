# ADR-0018: Bounding storage retained by vacant label slots

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.0

---

## Context

ADR-0017 reuses paragraphs and glyph vectors. Draining a vector leaves its capacity intact.
With 1,000 labels of 512 characters replaced by two-character labels, the host still reserved
12,290,000 bytes for strings and glyph vectors.

## Decision

Keep the slot index for every removed label. Keep the label itself only when its string and
glyph vector capacities total at most 4 KiB. A vacant slot without a label constructs a fresh
paragraph on reuse. Pending color updates skip slots that dropped their label.

The cutoff is a heuristic. It leaves room for ordinary short labels and excludes a 512-glyph
paragraph. It does not bound the internals of cosmic-text or the scene's own storage.

## Alternatives Considered

- Retaining every label favors immediate reuse after a large removal.
- Dropping every label would lose reuse for the common short strings measured in ADR-0017.
- Shrinking only the glyph vector leaves the old paragraph in the vacant slot.

## Consequences

On an Apple M4, macOS 26.6.2, ship builds, the same transition retained 98,000 bytes after
remount. Clear rose from 3.466 to 5.723 ms, remount fell from 4.021 to 2.579 ms. The ordinary
1,000-row scenario had a higher median peak footprint (107.44 to 109.49 MB). This decision
targets storage held after unmount. It gives no guarantee about process peak or when the
allocator returns memory. Repeated large mounts now allocate again.

## References

- ADR-0017
- [Commands, measurements and raw data](../benchmarks/2026-12-20-label-retention.md)
