use aratu_layout::Axis;

use super::Host;
use crate::heights::Heights;

impl Host {
    pub(super) fn measure_rows(&mut self) {
        for at in 0..self.panes.measured.len() {
            let index = self.panes.measured[at];
            let pane = &mut self.panes[index];
            let (depth, axis) = (pane.anchor_depth(), pane.way.axis);
            let Some(rows) = &mut pane.rows else {
                continue;
            };
            let Heights::Measured(heights) = &mut rows.heights else {
                continue;
            };
            let [left, top, width, height] = self.nodes.tree.rect(rows.spacer);
            let (above, across) = match axis {
                Axis::Horizontal => (left, height),
                Axis::Vertical => (top, width),
            };
            if across <= 0.0 {
                continue;
            }
            let anchor = pane.way.scrolled - f64::from(above) + depth;
            let anchored_row = heights.row_at(anchor, rows.gap);
            let old_offset = heights.offset(anchored_row, rows.gap);
            let measured = rows.measured_across.replace(across);
            let mut changed = measured.is_some_and(|before| before != across);
            if changed {
                heights.clear();
            }
            for row in &rows.mounted {
                if row.shown_index < heights.count() {
                    let [right, bottom] = self.nodes.tree.end(row.node);
                    let end = axis.component(right, bottom);
                    if end.is_finite() {
                        changed |= heights.set(row.shown_index, end.max(1.0));
                    }
                }
            }
            if changed {
                if anchor >= 0.0 && anchored_row < heights.count() {
                    let new_offset = heights.offset(anchored_row, rows.gap);
                    let pitch = heights.offset(anchored_row + 1, rows.gap) - new_offset;
                    pane.shift_scroll(new_offset + (anchor - old_offset).min(pitch) - anchor);
                }
                self.resize_spacer(index);
            }
        }
    }

    pub(super) fn measured_overflow(&self, pane: usize, node: usize) -> Option<f64> {
        let rows = self.panes[pane].rows.as_ref()?;
        if !matches!(rows.heights, Heights::Measured(_)) {
            return None;
        }
        let axis = self.panes[pane].way.axis;
        let [left, top, ..] = self.nodes.tree.rect(rows.spacer);
        let [.., width, height] = self.nodes.tree.rect(node);
        let [.., right, bottom] = self.nodes.tree.padding(node);
        let above = f64::from(axis.component(left, top));
        let insets = above + f64::from(axis.component(right, bottom));
        let extent = rows.heights.extent(rows.gap);
        Some(insets + extent - f64::from(axis.component(width, height)))
    }
}
