//! How far below its top the first line of text of a node is.

use super::{Contents, Flow};
use crate::style::{Align, Axis};
use crate::tree::NONE;

impl<C: Contents> Flow<'_, C> {
    /// How far the first baseline in a box of this size is from its top.
    pub(super) fn rise_of(&mut self, node: usize, size: [f32; 2], definite: bool) -> f32 {
        let style = &self.styles[node];
        self.nodes[node].answers.lost = true;
        let rise = match self.nodes[node].measured {
            true => {
                let width = (size[0] - style.pads()[0]).max(0.0);
                style.padding[1] + self.contents.baseline(node, width)
            }
            false => self.rise_inside(node, size, definite),
        };
        match style.scrolls {
            Some(Axis::Down) => rise.clamp(0.0, size[1]),
            _ => rise,
        }
    }

    /// Has all that is above a box placed only to be measured go over what is in them again.
    fn unsettle(&mut self, mut above: u32) {
        while above != NONE && !self.nodes[above as usize].unplaced {
            self.nodes[above as usize].unplaced = true;
            above = self.nodes[above as usize].parent;
        }
    }

    /// The baseline of the first child that has one, or the bottom if there is no child.
    fn rise_inside(&mut self, node: usize, size: [f32; 2], definite: bool) -> f32 {
        let style = &self.styles[node];
        let [x, y, ..] = self.nodes[node].place;
        self.put(node, [x, y], size, definite);
        self.unsettle(self.nodes[node].parent);
        let mut first = NONE;
        let mut next = self.nodes[node].first;
        while next != NONE {
            let asks = &self.styles[next as usize];
            if asks.in_flow() {
                let is_by_baseline = asks.align_self.unwrap_or(style.align) == Align::Baseline;
                if style.direction == Axis::Down || (is_by_baseline && !asks.margin_auto) {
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
        let pads = style.pads();
        let by = self.styles[first as usize].moved([size[0] - pads[0], size[1] - pads[1]]);
        y - by[1] + self.rise_of(first as usize, [width, height], definite)
    }
}
