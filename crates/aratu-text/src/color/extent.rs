//! How far the layers of a glyph go, for one whose font does not say.

use aratu_vector::{Affine, Rasterizer};
use read_fonts::model::Font;
use read_fonts::model::glyph::color::{Brush, CompositeMode, PaintSink};
use read_fonts::types::{BoundingBox, GlyphId, Matrix};

use super::{affine, outline, outline_box};

/// The bounds in font units of everything a glyph paints, for one with no clip box.
pub(super) struct Extent<'a> {
    font: &'a Font,
    rasterizer: Rasterizer,
    transforms: Vec<Affine>,
    pub(super) bounds: Option<BoundingBox<f32>>,
}

impl<'a> Extent<'a> {
    pub(super) fn new(font: &'a Font) -> Self {
        Self {
            font,
            rasterizer: Rasterizer::default(),
            transforms: vec![Affine::default()],
            bounds: None,
        }
    }

    /// Takes in what the outline drawn last goes over.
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

impl PaintSink for Extent<'_> {
    fn push_transform(&mut self, transform: Matrix<f32>) {
        let combined = self.transform().after(&affine(&transform));
        self.transforms.push(combined);
    }

    fn pop_transform(&mut self) {
        self.transforms.pop();
    }

    fn push_clip_glyph(&mut self, glyph: GlyphId) {
        let map = self.transform();
        outline(self.font, glyph, &map, &mut self.rasterizer);
        self.include();
    }

    fn push_clip_box(&mut self, clip_box: BoundingBox<f32>) {
        let map = self.transform();
        outline_box(&clip_box, &map, &mut self.rasterizer);
        self.include();
    }

    fn pop_clip(&mut self) {}

    fn fill(&mut self, _brush: Brush<'_>) {}

    fn push_layer(&mut self, _composite_mode: CompositeMode) {}

    fn pop_layer(&mut self) {}
}
