use aratu_vector::{PathCommand, Rasterizer};
use read_fonts::model::glyph::outline::PathSink;

pub(crate) struct OutlinePen<'a> {
    pub(super) rasterizer: &'a mut Rasterizer,
    pub(super) commands: Option<Vec<PathCommand>>,
}

impl<'a> OutlinePen<'a> {
    pub(crate) fn new(pen: &'a mut Rasterizer) -> Self {
        Self {
            rasterizer: pen,
            commands: None,
        }
    }

    fn push(&mut self, step: PathCommand) {
        self.rasterizer.push(step);
        if let Some(kept) = &mut self.commands {
            kept.push(step);
        }
    }
}

impl PathSink for OutlinePen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.push(PathCommand::Move([x, y]));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.push(PathCommand::Line([x, y]));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.push(PathCommand::Quad([[cx, cy], [x, y]]));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.push(PathCommand::Cubic([[cx0, cy0], [cx1, cy1], [x, y]]));
    }

    fn close(&mut self) {
        self.push(PathCommand::Close);
    }
}
