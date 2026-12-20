# ADR-0012: Scrolling as a Layer Offset

**Status:** Accepted
**Date:** 2026-12-20
**Version:** 1.0

---

## Context

**Current Situation:**
`aratu-ui` put every node of a screen in one scene layer. Content taller than the view ran past its
edge (`tiles` on a phone), and nothing could scroll.

**Problem:**
A scrolling list is the scenario mobile toolkits are compared on. Moving the rows one by one costs
in proportion to the list, on every frame of the gesture.

**Requirements:**

- A frame of scrolling costs the same whatever the number of rows
- Rows are cut at the box they scroll in, on every backend
- What comes after the scrolling element in the tree paints above its content
- A touch scrolls with the feel of the platform: a tap is still a tap, a release coasts

---

## Decision

**A scroll element's children live in scene layers of their own**, and scrolling sets those
layers' offset. The nodes keep the rectangles layout gave them.

- **`Layer::clip`** (`aratu-scene`): a rectangle of the view the layer may paint in, which its
  offset does not move. Hit testing stops at it. Metal and wgpu apply it as a scissor rectangle
  (`Viewport::scissor`); the compositor path as a parent `CALayer` that masks to its bounds. Two
  conformance cases cover it on the four stages.
- **Panes** (`aratu-ui`): the screen is one pane and each `scroll()` opens another for its
  children. A pane owns its scene layers in paint order. When a nested pane closes, what paints
  next in the outer one goes into a new layer, so tree order stays paint order.
- **After layout**, each pane's layers get the pane's box as clip and its accumulated scroll as
  offset, rounded to the physical pixel. A nested pane's clip is cut by the outer one's.
- **The content's height** is read from the direct children's boxes, only for a pane whose element
  layout visited. taffy's `content_size` feature would compute it for every node.
- **Input**: a wheel or trackpad scroll moves the innermost pane under the pointer that has
  somewhere to go. A touch scrolls once it has travelled 10 points, and stops being a tap.
  Released moving, the content coasts: its speed, measured over the last 100 ms, decays at
  UIKit's rate (0.998 per millisecond). A touch stops it; so does the end of the content.
- **`position(signal)`** ties a pane's position to a signal in both directions.

Measured on `examples/list` (MacBook M4, `--release`, 120 Hz, `--auto` scrolling 12 points per
frame, 600 frames, 3 runs, Metal path):

| Rows  | Main-thread work p50 | p99        | Uploaded per frame |
| ----- | -------------------: | ---------: | -----------------: |
| 200   | 111 to 151 µs        | 229 to 323 µs | 32 bytes        |
| 2,000 | 143 to 165 µs        | 281 to 292 µs | 32 bytes        |

The 32 bytes are the one layer uniform. There is no native arm for this scenario yet.

---

## Alternatives Considered

1. **Move every row's rectangle**: a write per node per frame, and the dirty pages uploaded with
   them. It is the cost the requirement rules out.
2. **A native `UIScrollView` driving the offset**: the platform's physics for free, but one more
   view per scroll element, a different mechanism per platform and nothing on macOS or Android.
   The decay rate is the one number taken from it.
3. **A stencil or an offscreen pass for the clip**: needed for rounded or rotated clips, which
   nothing asks for yet. A scissor is free.

---

## Consequences

### Positive

- A frame of scrolling writes one uniform, or one layer position on the compositor path, and
  places no node: 2,000 rows scroll at the cost of 200
- Taps land on what is under the finger after scrolling, with no extra bookkeeping: hit testing
  reads the same offset the renderer draws with

### Negative

- **Every row is mounted, laid out and drawn**, visible or not: the first frame and the GPU work
  grow with the list.
  - **Mitigation:** the virtualized list (roadmap), on top of the same panes.
- **No overscroll bounce, no scroll indicators, vertical only.**
- **Each pane adds scene layers**: two draw calls per layer on the GPU paths.
- **One touch at a time**: a second finger is ignored (ADR-0011).

### Neutral

- A scroll element shrinks to the room its parent has; its automatic minimum size is zero.

---

## References

- ADR-0002, ADR-0008, ADR-0010, ADR-0011
- `crates/aratu-ui/src/host.rs` (`Pane`), `crates/aratu-scene/src/layer.rs` (`Layer::clip`)
- `examples/list`
