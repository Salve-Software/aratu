//! The bounds of a color glyph whose font has no clip box for it.

use aratu_vector::{Affine, Rasterizer};
use read_fonts::model::Font;
use read_fonts::model::glyph::color::{Brush, CompositeMode, PaintSink};
use read_fonts::types::{BoundingBox, GlyphId, Matrix};

use super::{draw_box, draw_outline, to_affine};

pub(super) struct BoundsSink<'a> {
    font: &'a Font,
    rasterizer: Rasterizer,
    transforms: Vec<Affine>,
    pub(super) bounds: Option<BoundingBox<f32>>,
}

impl<'a> BoundsSink<'a> {
    pub(super) fn new(font: &'a Font) -> Self {
        Self {
            font,
            rasterizer: Rasterizer::default(),
            transforms: vec![Affine::default()],
            bounds: None,
        }
    }

    fn include(&mut self) {
        let Some([low, high]) = self.rasterizer.bounds() else {
            return;
        };
        let area = self.bounds.unwrap_or(BoundingBox {
            x_min: low[0],
            y_min: low[1],
            x_max: high[0],
            y_max: high[1],
        });
        self.bounds = Some(BoundingBox {
            x_min: area.x_min.min(low[0]),
            y_min: area.y_min.min(low[1]),
            x_max: area.x_max.max(high[0]),
            y_max: area.y_max.max(high[1]),
        });
    }

    fn transform(&self) -> Affine {
        *self.transforms.last().expect("the base transform")
    }
}

impl PaintSink for BoundsSink<'_> {
    fn push_transform(&mut self, transform: Matrix<f32>) {
        let combined = self.transform().after(&to_affine(&transform));
        self.transforms.push(combined);
    }

    fn pop_transform(&mut self) {
        self.transforms.pop();
    }

    fn push_clip_glyph(&mut self, glyph: GlyphId) {
        let map = self.transform();
        draw_outline(self.font, glyph, &map, &mut self.rasterizer);
        self.include();
    }

    fn push_clip_box(&mut self, clip_box: BoundingBox<f32>) {
        let map = self.transform();
        draw_box(&clip_box, &map, &mut self.rasterizer);
        self.include();
    }

    fn pop_clip(&mut self) {}

    fn fill(&mut self, _brush: Brush<'_>) {}

    fn push_layer(&mut self, _composite_mode: CompositeMode) {}

    fn pop_layer(&mut self) {}
}
