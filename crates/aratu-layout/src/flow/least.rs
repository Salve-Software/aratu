//! How low a box can be made when the column around it is too full: what scrolls in it gives way, and
//! the rest stays as tall as it is.

use super::lines::total_gap;
use super::{Flow, clamp_size};
use crate::grid::PixelStyle;
use crate::style::Axis;
use crate::tree::{Marks, NONE, Node};

impl Flow<'_> {
    pub(super) fn least_height(&mut self, node: usize, width: f32) -> f32 {
        let style = self.style(node);
        let Node { first, ways, .. } = self.nodes[node];
        if style.scrolls.goes_along(Axis::Vertical) {
            return style.padding_size()[1];
        }
        let whole = self.content_height(node, width);
        if first == NONE || ways.has(Marks::RULES) || style.wraps {
            return whole;
        }
        let known = self.found.least_heights.get(&(node as u32));
        if let Some([_, height]) = known.filter(|[asked, _]| *asked == width) {
            return *height;
        }
        if ways.has(Marks::FRACTIONS) {
            self.resolve_for_height(node, width);
        }
        let height = self.least_height_of_content(node, style, width);
        self.note_least_height(node, [width, height]);
        height
    }

    // For the rest of the layout. In the next, a change of what is inside has it asked again.
    fn note_least_height(&mut self, node: usize, answer: [f32; 2]) {
        self.found.least_heights.insert(node as u32, answer);
        self.nodes[node].answers.lost = true;
    }

    fn least_height_of_content(&mut self, node: usize, style: PixelStyle<'_>, width: f32) -> f32 {
        let pads = style.padding_size();
        let inside = [(width - pads[0]).max(0.0), f32::NAN];
        let (from, lines) = (self.items.len(), self.lines.len());
        self.push_flow_items(node, inside, false);
        let least = match style.direction {
            Axis::Horizontal => {
                self.push_lines(from, style, inside[0]);
                self.least_height_of_row(from)
            }
            Axis::Vertical => {
                let gaps = total_gap(self.items.len() - from, style.main_gap());
                gaps + self.least_height_of_column(from, style)
            }
        };
        self.items.truncate(from);
        self.lines.truncate(lines);
        least + pads[1]
    }

    fn least_height_of_row(&mut self, from: usize) -> f32 {
        let mut tallest = 0.0_f32;
        for at in from..self.items.len() {
            let item = self.items[at];
            let node = item.node as usize;
            let height = if item.stretched || self.style(node).has_height_fraction() {
                let least = self.least_height(node, item.main);
                clamp_size(least, item.cross_least, item.cross_most)
            } else {
                item.cross
            };
            tallest = tallest.max(height + item.cross_margins);
        }
        tallest
    }

    fn least_height_of_column(&mut self, from: usize, style: PixelStyle<'_>) -> f32 {
        let mut sum = 0.0;
        for at in from..self.items.len() {
            let item = self.items[at];
            let asks = self.style(item.node as usize);
            let height = if style.shrink_of(asks) == 0.0 {
                item.main
            } else if item.least.is_nan() {
                self.min_main_size(at, style, false)
            } else {
                item.least
            };
            sum += height + item.main_margins;
        }
        sum
    }
}
