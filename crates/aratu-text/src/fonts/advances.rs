//! The advances of the glyphs of a variable font. The font tells how each one changes in tens of
//! regions of its axes, and the words of an app are of the same few letters.

use std::cell::Cell;

use harfrust::{FontFuncs, GlyphId, ShaperFont};

const SLOTS: usize = 512;

#[derive(Clone, Copy)]
struct Advance {
    glyph: u32,
    units: i32,
}

pub(super) struct Advances(Box<[Cell<Advance>; SLOTS]>);

impl Advances {
    pub(super) fn new() -> Self {
        let none = Advance {
            glyph: u32::MAX,
            units: 0,
        };
        Self(Box::new(std::array::from_fn(|_| Cell::new(none))))
    }
}

impl FontFuncs for Advances {
    fn glyph_h_advance(&self, font: &ShaperFont, glyph: GlyphId) -> i32 {
        let id = glyph.to_u32();
        let slot = &self.0[id as usize % SLOTS];
        let known = slot.get();
        if known.glyph == id {
            return known.units;
        }
        let units = font.default_glyph_h_advance(glyph);
        slot.set(Advance { glyph: id, units });
        units
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts::{FontRequest, Fonts};

    #[test]
    fn an_advance_is_the_one_of_the_font_whatever_was_asked_before() {
        let mut fonts = Fonts::new();
        let request = FontRequest {
            weight: 650,
            size: 17,
            ..FontRequest::default()
        };
        let cut = fonts.interface_font(request);
        let font = ShaperFont::new(&fonts.instance(cut).font);
        let advances = Advances::new();
        let slots = SLOTS as u32;
        for id in (0..40).flat_map(|id| [id, id + slots, id, id + 2 * slots]) {
            let glyph = GlyphId::new(id);
            let known = advances.glyph_h_advance(&font, glyph);
            assert_eq!(known, font.default_glyph_h_advance(glyph), "glyph {id}");
        }
    }
}
