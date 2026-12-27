# ADR-0007: Text through a Glyph Atlas

**Status:** Accepted
**Date:** 2026-12-19
**Version:** 1.3

---

## Context

**Problem:**
Text is most of almost every screen. In UIKit and on Android each label is rasterized on the CPU
into a bitmap of its own. Aratu needs text that follows the same rules as the rest: one instance per
glyph, one draw call per layer, uploading only what changed.

**Requirements:**

- A glyph is rasterized once, not once per label
- Moving a label redoes nothing
- Both backends produce the same pixels

---

## Decision

- **Shaping by HarfRust, all the rest by `aratu-text`** (version 1.3, ADR-0059): the choice of a
  font, line breaking, bidirectional text, and glyphs drawn by a rasterizer of its own (ADR-0058).
  Until then cosmic-text 0.19 did it, with swash.
- **Coverage atlas in the scene:** a texture of one byte per texel (`Atlas`), with shelf allocation
  and one texel of gutter between neighbors. The GPU receives only the rectangle that changed. It
  grows, and drops what no layer draws (version 1.2, ADR-0031).
- **A glyph is an instance:** the second `Store` of each layer holds the destination rectangle and
  the source rectangle in the atlas. One more draw call per layer that has text.
- **Rasterization at device size:** the glyph is generated at `size x scale` pixels and drawn
  one-to-one, with linear sampling.
- **The label keeps the shaped paragraph** (`Paragraph`), to measure and emit without shaping again.
- **Text is laid out from cached words** (version 1.1, ADR-0023), whichever way it runs since version
  1.3 (ADR-0059).
- **Only the interface font at startup.** Reading all the installed fonts cost 8 ms with the file
  cache warm and 82 ms cold, and the first label another 4 to 6 ms choosing among them. Another font
  is opened with the first text the interface font does not cover, and it is the one the platform
  names (ADR-0029).

Measured in `tiles --auto` (MacBook M4, `--release`, one label and eight tiles changing per frame,
118 fps):

| `update` stage per frame          | Value  |
| --------------------------------- | ------ |
| Shaping the text twice per change | 281 µs |
| Keeping the paragraph per label   | 198 µs |

The first frame used to upload the whole atlas (1,055,008 bytes); uploading only the shelves in use,
it went to 38,176.

---

## Alternatives Considered

- **CoreText on iOS and the equivalent on Android.** It gives the system font and the exact
  rendering of the platform, emoji included. Rejected for now: it is two implementations, and the
  comparison between backends would stop being pixel for pixel. It may come back as a glyph source
  behind the same interface.
- **parley with swash.** More modular and lighter than cosmic-text. Passed over out of familiarity,
  not because of a measurement; ADR-0059 looks at it again.
- **Glyph SDF**, which scales without rasterizing again. It loses sharpness at small type sizes,
  which is the common case in UI, and it is not needed: the size in pixels is known.
- **One bitmap per label.** It is what the platforms do and what we want to avoid.

---

## Consequences

**Positive:**

- Repeated text costs memory once; moving a label is changing instance positions
- The same conformance tests cover Metal and wgpu

**Negative:**

- **The first glyph outside the interface font stalls a frame** on Linux and Windows, where all the
  fonts are read then. Elsewhere the platform names the font (ADR-0029).
- **The path of the interface font is fixed per system** (`/System/Library/Fonts/SFNS.ttf` on
  macOS), but on Linux, where it is the first of a few known names. The iOS ones were not checked on
  a device.
- **The atlas has one channel.** Color glyphs are images of the scene (ADR-0029).
- **All the text of a layer paints on top of all of its quads.** A panel that should cover a text
  has to be in another layer (ADR-0024).
- **Changing a label costs 15 µs in a hot loop** (`time_a_label_change`: 13 shaping the text, 2 in
  layout and in the scene). Inside the app, at 120 Hz, the code runs cold every frame and costs
  more; how much has not been isolated.
- **The text engine is ours to keep** (ADR-0059). In exchange, `aratu-text` has 25 crates under it,
  where it had 43.

---

## Prior Art

- [Leveraging Rust and the GPU to render user interfaces at 120
  FPS](https://zed.dev/blog/videogame), by Zed: each glyph rasterized once, in variants for the
  parts of a pixel that it may stand at, and drawn from an atlas.
- [Adventures in Text Rendering](https://www.warp.dev/blog/adventures-text-rendering-kerning-glyph-atlases),
  by Warp: why a few variants of each glyph are enough.

---

## References

- `crates/aratu-text/`, `crates/aratu-scene/src/atlas.rs`
- `crates/aratu-render/src/conformance.rs` (glyph cases)
- ADR-0002, ADR-0003, ADR-0017, ADR-0023, ADR-0029, ADR-0031, ADR-0058, ADR-0059
