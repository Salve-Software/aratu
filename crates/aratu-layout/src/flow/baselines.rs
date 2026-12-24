use super::{Flow, Measure};
use crate::style::{Align, Axis};
use crate::tree::NONE;

impl<C: Measure> Flow<'_, C> {
    pub(super) fn baseline_of(&mut self, node: usize, size: [f32; 2], definite: bool) -> f32 {
        let style = self.style(node);
        self.nodes[node].answers.lost = true;
        let rise = if self.nodes[node].measured {
            let width = (size[0] - style.padding_size()[0]).max(0.0);
            let rise = self.contents.baseline(node, self.styles.grid.points(width));
            style.pads()[1] + self.styles.grid.pixels(rise)
        } else {
            self.first_child_baseline(node, size, definite)
        };
        match style.scrolls {
            Some(Axis::Vertical) => rise.clamp(0.0, size[1]),
            _ => rise,
        }
    }

    fn invalidate_ancestors(&mut self, mut above: u32) {
        while above != NONE && !self.nodes[above as usize].unplaced {
            self.nodes[above as usize].unplaced = true;
            above = self.nodes[above as usize].parent;
        }
    }

    fn first_child_baseline(&mut self, node: usize, size: [f32; 2], definite: bool) -> f32 {
        let style = self.style(node);
        let [x, y, ..] = self.nodes[node].place;
        self.place_node(node, [x, y], size, definite);
        self.invalidate_ancestors(self.nodes[node].parent);
        let mut first = NONE;
        let mut next = self.nodes[node].first;
        while next != NONE {
            let asks = self.style(next as usize);
            if asks.in_flow() {
                let is_by_baseline = asks.align_self.unwrap_or(style.align) == Align::Baseline;
                if style.direction == Axis::Vertical || (is_by_baseline && !asks.margin_auto) {
                    first = next;
                    break;
                }
                first = if first == NONE { next } else { first };
            }
            next = self.nodes[next as usize].next;
        }
        if first == NONE {
            return size[1];
        }
        let child = &self.nodes[first as usize];
        let ([_, y, width, height], definite) = (child.place, child.definite);
        let pads = style.padding_size();
        let by = self
            .style(first as usize)
            .relative_offset([size[0] - pads[0], size[1] - pads[1]]);
        y - by[1] + self.baseline_of(first as usize, [width, height], definite)
    }
}
