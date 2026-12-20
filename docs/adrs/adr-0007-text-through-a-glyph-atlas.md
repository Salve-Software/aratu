# ADR-0007: Text through a Glyph Atlas, with Shaping by cosmic-text

**Status:** Accepted
**Date:** 2026-12-19
**Version:** 1.1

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

- **Shaping and line breaking: cosmic-text 0.19** (`aratu-text`). Rasterization by swash, which
  comes along with it.
- **Coverage atlas in the scene:** a texture of one byte per texel (`Atlas`, 1024 x 1024), with
  shelf allocation and one texel of gutter between neighbors. The GPU receives only the rectangle
  that changed.
- **A glyph is an instance:** the second `Store` of each layer holds the destination rectangle and
  the source rectangle in the atlas. One more draw call per layer that has text.
- **Rasterization at device size:** the glyph is generated at `size x scale` pixels and drawn
  one-to-one, with linear sampling.
- **The label keeps the shaped paragraph** (`Paragraph`), to measure and emit without shaping again.
- **Left-to-right text is laid out from cached words** (version 1.1, ADR-0023). cosmic-text
  shapes each word once and lays out text with right-to-left runs.
- **Only the interface font at startup.** Reading all the installed fonts cost 8 ms with the file
  cache warm and 82 ms cold, and the first label another 4 to 6 ms choosing among them. Reading only
  the system one, 2.8 ms and 0.14 ms with the cache warm (`time_the_first_label`). The others come
  in with the first text that has a glyph the interface font does not cover.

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
  not because of a measurement; it is worth comparing when text enters a benchmark.
- **Glyph SDF**, which scales without rasterizing again. It loses sharpness at small type sizes,
  which is the common case in UI, and it is not needed: the size in pixels is known.
- **One bitmap per label.** It is what the platforms do and what we want to avoid.

---

## Consequences

**Positive:**

- Repeated text costs memory once; moving a label is changing instance positions
- The same conformance tests cover Metal and wgpu

**Negative:**

- **The first glyph outside the interface font stalls a frame**: that is when all the fonts are
  read, 8 ms warm and 82 ms cold, in the middle of the session. Future mitigation: asking CoreText
  only for the font that covers that glyph.
- **The path of the interface font is fixed per system** (`/System/Library/Fonts/SFNS.ttf` on
  macOS). The iOS ones were not checked on a device. If none exists, all the fonts are read at
  startup, as before.
- **No emoji and no color glyph.** The atlas has one channel; a color image is discarded.
- **The atlas neither grows nor evicts.** When it fills up, a new glyph does not appear.
- **All the text of a layer paints on top of all of its quads.** A panel that should cover a text
  has to be in another layer.
- **Changing a label costs 15 µs in a hot loop** (`time_a_label_change`: 13 shaping the text, 2 in
  layout and in the scene). Inside the app, at 120 Hz, the code runs cold every frame and costs
  more; how much has not been isolated.
- **cosmic-text brings 46 crates** into the binary (`cargo tree -p aratu-text`). Size to be
  measured.

---

## References

- `crates/aratu-text/`, `crates/aratu-scene/src/atlas.rs`
- `crates/aratu-render/src/conformance.rs` (glyph cases)
- ADR-0002, ADR-0003, ADR-0017, ADR-0023
