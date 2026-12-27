# ADR-0102: Gradients of Many Colors

**Status:** Accepted
**Date:** 2026-12-25
**Version:** 1.0

---

## Context

A gradient had two colors and went through its whole box, as its style has room for two colors and
an angle (ADR-0053). Skies, shimmers, lists that fade out at both ends and most of the gradients in
design tools have more colors, with a place for each, and many start and end inside of the box.
Until now they took a box for each pair of colors, which leaves seams where those boxes do not end
at whole pixels, and works for lines along the sides only.

## Decision

**A gradient that a style has room for stays there. Any other is in a table of the scene, the
`Ramps`, and the style has its number.** An element asks for a gradient, and does not know which of
the two it got. Equal gradients have one number, so a list of a thousand cards with the same one has
one entry.

**The colors of an entry are worked out once, in a row of an image.** A row has 1,016 texels of
color, and then the numbers of the line. A pixel samples its row where it is along the line,
whatever the number of colors. The shader of the pictures does it: only the part that places the
four corners is new, and there is no new pipeline to make when an app starts. The image goes to the
render thread and to the GPU as any other that changes in part.

**Nobody counts who uses an entry.** Once the table is full, the scene looks through the styles of
its quads and takes the numbers that none has. If fewer than half are free then, it makes room for
twice as many, up to 4,096. A style also has a version of its entry, so that it is another style
when its number has another gradient.

**Colors are mixed with their alpha, as in CSS.** One that fades into `Rgba::TRANSPARENT` keeps its
hue. Core Animation mixes the alpha apart, and white went through gray on its way out, also with two
colors. It now gets the color beside a clear one instead of black, and steps between two colors when
both they and their alpha change.

**A line between two points is straight or stretched, whatever the system.** `between` is crossed at
right angles in the box, as a `LinearGradient` of Android, SwiftUI and Flutter. `stretched_between`
is crossed at right angles in a square that is then stretched to the box, as a `CAGradientLayer`. In
a box that is not square they are different, and an app that has to look like another one needs the
one that it had.

## Alternatives Considered

- **A box for each pair of colors**, painted only between their places. It takes no table and as
  many layers of paint as there are pairs, all of them as large as the box.
- **The colors in a buffer that each pixel searches.** It is exact where one color ends and another
  starts, takes longer the more colors there are, and is one more thing to bind in every backend.
- **The colors in the slots after the box.** Then a quad is no longer one slot, for everything that
  moves, hides, copies or compares them.
- **An owner that counts its uses.** Styles are copied by templates, by layers that come and go and
  by the tests. Each would have to count, for a table that is hardly ever full.
- **A larger style.** Every box would pay for it.

## Consequences

60 boxes of 390 x 860 points over each other, 3 pixels a point, Metal on a MacBook M4, `--release`,
the best of 216 frames:

| | |
| --- | ---: |
| A fill | 4.28 ms |
| Two colors, in the style | 7.81 ms |
| Three colors | 7.48 ms |
| Nine colors | 8.02 ms |
| A picture | 6.96 ms |

Painted by the processor, a box of 1,080 x 2,400 pixels, the best of 40:

| | Two colors | Three |
| --- | ---: | ---: |
| Down, opaque | 0.13 ms | 0.13 ms |
| At an angle, opaque | 0.26 ms | 0.41 ms |
| At an angle, seen through | 0.54 ms | 0.96 ms |

- A new gradient takes 0.24 µs to get its number and 3.2 µs to be painted; one that the scene knows
  takes 0.06 µs. One that changes in each frame sends 4 KB with it.
- An app that has none pays nothing. The first one takes 32 KB, for eight rows.
- Where one color ends and the next starts at the same place, the edge is soft over 1/1,016 of the
  line: 2.6 pixels over the height of a phone.
- `Gradient` is no longer `Copy`. It takes 16 bytes, and the colors of a longer one are shared by
  its copies.
- To mount a card of four boxes takes 15,409 instructions and not 15,353, and to change a color 442
  and not 441.

## Prior Art

- [Color stops](https://drafts.csswg.org/css-images-3/#color-stop-fixup) in CSS: where a color with
  no place goes, and colors mixed with their alpha.
- [`Ramps`](https://docs.rs/vello_encoding/latest/vello_encoding/struct.Ramps.html) of Vello: the
  colors of all gradients in one image, a row for each.

## References

- [ADR-0053](adr-0053-shadows-and-gradients-in-the-one-quad.md),
  [ADR-0101](adr-0101-a-radius-for-each-corner.md)
- `crates/aratu-scene/src/{gradient,ramps}.rs`, `crates/aratu-render/src/shaders/picture.wgsl`,
  `crates/aratu-metal/src/boxes/gradients.rs`, `crates/aratu-raster/src/ramps.rs`,
  `crates/aratu-render/src/conformance/gradients.rs`
