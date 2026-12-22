//! Hands the steps of a glyph's outline to the rasterizer.

use aratu_vector::{Rasterizer, Step};
use read_fonts::model::glyph::outline::PathSink;

/// Hands a rasterizer the outline of a glyph as fonts tell it, and keeps it when it has where to.
pub(crate) struct Outline<'a> {
    pub(super) pen: &'a mut Rasterizer,
    pub(super) kept: Option<Vec<Step>>,
}

impl<'a> Outline<'a> {
    pub(crate) fn new(pen: &'a mut Rasterizer) -> Self {
        Self { pen, kept: None }
    }

    fn take(&mut self, step: Step) {
        self.pen.take(step);
        if let Some(kept) = &mut self.kept {
            kept.push(step);
        }
    }
}

impl PathSink for Outline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.take(Step::Move([x, y]));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.take(Step::Line([x, y]));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.take(Step::Quad([[cx, cy], [x, y]]));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.take(Step::Cubic([[cx0, cy0], [cx1, cy1], [x, y]]));
    }

    fn close(&mut self) {
        self.take(Step::Close);
    }
}
