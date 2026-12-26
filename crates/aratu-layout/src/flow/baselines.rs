use super::lines::EPSILON;
use super::{Flow, VERTICAL};
use crate::style::{Align, Axis};
use crate::tree::{NONE, Node};

impl Flow<'_> {
    pub(super) fn baseline_of(&mut self, node: usize, size: [f32; 2], definite: bool) -> f32 {
        let style = self.style(node);
        if self.nodes[node].has_rules {
            return self.baseline_of_arranged(node, size, definite);
        }
        self.nodes[node].answers.lost = true;
        let rise = if self.nodes[node].measured {
            let height = (size[1] - style.padding_size()[1]).max(0.0);
            let rise = self
                .contents
                .baseline(node, self.styles.grid.points(height));
            style.pad_before(VERTICAL) + self.styles.grid.pixels(rise)
        } else {
            self.first_child_baseline(node, size, definite)
        };
        if style.scrolls.goes_along(Axis::Vertical) {
            rise.clamp(0.0, size[1])
        } else {
            rise
        }
    }

    fn invalidate_ancestors(&mut self, mut above: u32) {
        while above != NONE && !self.nodes[above as usize].laid_in[0].is_nan() {
            self.nodes[above as usize].laid_in = Node::NO_SIZE;
            above = self.nodes[above as usize].parent;
        }
    }

    // From margin to margin, wherever its insets move it.
    fn span_in_row(&self, node: usize, inside: [f32; 2], reversed: bool) -> [f32; 2] {
        let asks = self.style(node);
        let [x, _, width, _] = self.nodes[node].place;
        let [before, _, after, _] = asks.margins(inside[0]);
        let start = x - asks.relative_offset(inside)[0];
        let [start, end] = [start - before, start + width + after];
        if reversed {
            [-end, -start]
        } else {
            [start, end]
        }
    }

    fn first_child_baseline(&mut self, node: usize, size: [f32; 2], definite: bool) -> f32 {
        let style = self.style(node);
        let is_as_it_was = self.nodes[node].is_placed_with(size, definite);
        let [x, y, ..] = self.nodes[node].place;
        self.place_node(node, [x, y], size, definite);
        if !is_as_it_was {
            self.invalidate_ancestors(self.nodes[node].parent);
        }
        let pads = style.padding_size();
        let inside = [size[0] - pads[0], size[1] - pads[1]];
        let (mut first, mut line_end) = (NONE, f32::NEG_INFINITY);
        let mut next = self.nodes[node].first;
        while next != NONE {
            let asks = self.style(next as usize);
            if asks.in_flow() {
                if style.wraps {
                    let [start, end] = self.span_in_row(next as usize, inside, style.reversed);
                    if start < line_end - EPSILON {
                        break;
                    }
                    line_end = end;
                }
                let is_by_baseline = asks.align_self.unwrap_or(style.align) == Align::Baseline;
                let is_held = asks.margins.count_auto(VERTICAL) == 0;
                let is_column = style.direction == Axis::Vertical;
                if is_column && !style.reversed || !is_column && is_by_baseline && is_held {
                    first = next;
                    break;
                }
                let is_higher = is_column && style.reversed;
                first = if first == NONE || is_higher {
                    next
                } else {
                    first
                };
            }
            next = self.nodes[next as usize].next;
        }
        if first == NONE {
            return size[1];
        }
        let child = &self.nodes[first as usize];
        let ([_, y, width, height], definite) = (child.place, child.definite);
        let by = self.style(first as usize).relative_offset(inside);
        y - by[1] + self.baseline_of(first as usize, [width, height], definite)
    }
}
