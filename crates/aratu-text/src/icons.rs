//! SVG icons, handled as the glyphs of a made-up font.

use aratu_scene::Atlas;
use aratu_vector::{Drawing, Mask, Rasterizer};
use rustc_hash::FxHashMap;

/// An SVG icon, drawn at the size and in the color of the text around it.
#[derive(Clone, Copy, Debug)]
pub struct Icon {
    pub svg: &'static str,
}

impl Icon {
    pub const fn new(svg: &'static str) -> Self {
        Self { svg }
    }

    fn address(self) -> (usize, usize) {
        (self.svg.as_ptr().addr(), self.svg.len())
    }
}

impl PartialEq for Icon {
    fn eq(&self, other: &Self) -> bool {
        self.address() == other.address()
    }
}

#[derive(Default)]
pub(crate) struct Icons {
    known: FxHashMap<(usize, usize), u16>,
    drawings: Vec<Drawing>,
}

impl Icons {
    pub(crate) fn index_of(&mut self, icon: Icon) -> u16 {
        *self.known.entry(icon.address()).or_insert_with(|| {
            self.drawings
                .push(Drawing::parse(icon.svg).unwrap_or_default());
            u16::try_from(self.drawings.len() - 1).expect("fewer than 65,536 icons")
        })
    }

    pub(crate) fn cover<'a>(
        &self,
        number: u16,
        size: f32,
        rasterizer: &'a mut Rasterizer,
    ) -> Option<Mask<'a>> {
        let drawing = &self.drawings[usize::from(number)];
        drawing.cover([0.0, -size], [size; 2], Atlas::LARGEST, rasterizer)
    }
}
