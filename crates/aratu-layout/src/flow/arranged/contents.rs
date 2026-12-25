//! The size of a text for rules, which is without its padding.

use super::answers::most_of;
use crate::arrange::{Extent, Room, Size};
use crate::flow::{AvailableWidth, Flow};

impl Flow<'_> {
    // The answers are kept as flexbox keeps them, with the padding.
    pub(crate) fn measure(&mut self, node: usize, room: Room) -> Size {
        let pads = self.style(node).padding_size();
        let width = match room.width() {
            Extent::Exact(width) => width,
            room => self.measured_width(node, room, pads[0]),
        };
        let height = match room.height() {
            Extent::Exact(height) => height,
            room => self.measured_height(node, width, pads).min(most_of(room)),
        };
        Size { width, height }
    }

    fn measured_width(&mut self, node: usize, room: Extent, pads: f32) -> f32 {
        let grid = self.styles.grid;
        let (inside, around) = match room {
            Extent::Least => (AvailableWidth::MinContent, AvailableWidth::MinContent),
            Extent::Free => (AvailableWidth::MaxContent, AvailableWidth::MaxContent),
            Extent::Exact(room) | Extent::AtMost(room) => {
                let inside = grid.snap(room);
                let around = AvailableWidth::Definite(inside + pads);
                (AvailableWidth::Definite(inside), around)
            }
        };
        if let Some(width) = self.cached_width(node, around, f32::NAN) {
            return grid.points(width - pads);
        }
        let width = self.text_width(node, inside);
        self.cache_width(node, around, f32::NAN, width + pads);
        grid.points(width)
    }

    fn measured_height(&mut self, node: usize, width: f32, pads: [f32; 2]) -> f32 {
        let grid = self.styles.grid;
        let inside = grid.snap(width);
        let around = inside + pads[0];
        let known = self.nodes[node].answers.heights;
        if let Some([_, height]) = known.iter().find(|[asked, _]| *asked == around) {
            return grid.points(height - pads[1]);
        }
        let height = self.contents.height(node, grid.points(inside));
        let height = grid.pixels_that_fit_height(height);
        let answers = &mut self.nodes[node].answers;
        answers.lost |= !known[1][0].is_nan();
        answers.heights = [[around, height + pads[1]], known[0]];
        grid.points(height)
    }
}
