# ADR-0063: Parts of a text set apart

**Status:** Accepted
**Date:** 2026-12-28
**Version:** 1.2

---

## Context

A text had one weight, one color and one font. A sentence with a word in bold, or with a link, had to
be a row of texts, which does not break into lines as one. A chat with names, mentions and links could
not be written.

The glyphs of a paragraph already know their font (ADR-0059), and each has a color of its own in the
scene. The words of the cache are known by their style. What was missing was a way to say where one
style ends and the next begins.

## Decision

**`rich` shows spans, one after the other, as a single paragraph.** Each may have a weight, a slant, a
font, a color, a line under it or through it, a color behind it, or be an icon. What a span does not say is as in the
element, where size, line height and alignment are, for all of it:

```rust
rich([
    span("By going on you agree to "),
    span("the terms").color(BLUE).underline().on_tap(open),
    span("."),
])
```

**Lines are broken over the whole text**, and a word that two spans share is not broken between them.
The shaper goes from the first byte to the last, and changes its style where a span ends. The parts of
such a word are shaped apart, and only there.

**A color is looked up as a glyph is placed**, by the number of the glyph. A text with no spans does
not look: it is placed by code of its own.

**The line under letters is made of glyphs.** A block 64 pixels wide and as thick as the font says is
drawn once into the atlas, all covered. A line is as many pieces of it as it takes, each at whole
pixels. Scrolling, clipping, fading, layers and the drawing of enlarged texts treat it as letters.

**A link is a range of bytes, and no element.** A finger that lands on the text looks for the link
whose letters it is on, or within 4 points of. If there is one, what is around the text hears nothing.
Assistive technologies are told the whole text, and then each link as a button with its own box.

## Alternatives Considered

- **Elements inside a text, laid out among its words.** It is what browsers do. Layout would have to
  place boxes in lines, and each word in bold would be a node.
- **Markup in the string.** Text that people wrote would have to be escaped, and a tag that is not
  closed is found when it shows.
- **Quads for the lines.** Quads are under every glyph of a layer. They would have to be placed, moved,
  recolored and removed beside the glyphs by every path that does so.
- **Spans of several sizes.** Rows would not all be as tall, which lists of rows, carets and long
  texts count on. Two texts in a row stand on one baseline already.

## Consequences

In 300 random texts of Latin, Hebrew, Arabic, Han and emoji, at random widths, spans that change only
the color leave every glyph where a text without spans has it (`crates/aratu-text/src/span_tests.rs`).

MacBook M4, `--release`, a label of 23 letters given another text, laid out and placed:

| | |
| --- | ---: |
| With no spans, before | 0.34 µs |
| With no spans, after | 0.34 to 0.35 µs |
| In three spans, one of them bold | 0.51 µs |
| The same, with a line under it | 0.55 µs |

The lines go through the letters that hang below them, where browsers leave a gap.

With `selectable`, the text is selected and copied as one, without its icons. A click on a link opens
it and a drag over it selects. A text with styles that is written in has lines, and not spans
(ADR-0139).

Letters that join do so only within a span of one font. A color alone does not part them.

A text whose spans read a signal is laid out whole when it changes, also when only a color did.

## References

- [ADR-0023](adr-0023-text-from-cached-words.md),
  [ADR-0027](adr-0027-an-accessibility-tree-from-the-elements.md),
  [ADR-0059](adr-0059-one-text-engine-over-harfrust.md),
  [ADR-0062](adr-0062-icons-as-glyphs-and-drawings-from-svg.md),
  [ADR-0139](adr-0139-a-text-with-styles-that-is-written-in.md)
- `crates/aratu-text/src/spans.rs`, `crates/aratu-ui/src/rich.rs`, `crates/aratu-ui/src/host/links.rs`,
  `examples/search`
