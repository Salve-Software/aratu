use crate::heights::Heights;

use super::Host;

impl Host {
    pub(super) fn measure_rows(&mut self) {
        for at in 0..self.measured_panes.len() {
            let index = self.measured_panes[at];
            let pane = &mut self.panes[index];
            let Some(rows) = &mut pane.rows else {
                continue;
            };
            let Heights::Measured(heights) = &mut rows.heights else {
                continue;
            };
            let spacer = self.tree.unrounded_layout(self.layout_nodes[rows.spacer]);
            if spacer.size.width <= 0.0 {
                continue;
            }
            let top = pane.scrolled - f64::from(spacer.location.y);
            let first = heights.visible(top, top, rows.gap).0;
            let old_offset = heights.offset(first, rows.gap);
            let mut changed = rows
                .measured_width
                .replace(spacer.size.width)
                .is_some_and(|width| width != spacer.size.width);
            if changed {
                heights.clear();
            }
            for row in &rows.mounted {
                if row.shows < heights.count() {
                    let layout = self.tree.unrounded_layout(self.layout_nodes[row.node]);
                    if layout.size.height.is_finite() {
                        changed |= heights.set(row.shows, layout.size.height.max(1.0));
                    }
                }
            }
            if changed {
                if top >= 0.0 && first < heights.count() {
                    let new_offset = heights.offset(first, rows.gap);
                    let pitch = heights.offset(first + 1, rows.gap) - new_offset;
                    pane.scrolled += new_offset + (top - old_offset).min(pitch) - top;
                }
                self.resize_spacer(index);
            }
        }
    }

    pub(super) fn measured_extent(&self, pane: usize, node: usize) -> Option<f64> {
        let rows = self.panes[pane].rows.as_ref()?;
        if !matches!(rows.heights, Heights::Measured(_)) {
            return None;
        }
        let layout = self.tree.unrounded_layout(self.layout_nodes[node]);
        let spacer = self.tree.unrounded_layout(self.layout_nodes[rows.spacer]);
        let insets = f64::from(spacer.location.y) + f64::from(layout.padding.bottom);
        Some((insets + rows.heights.extent(rows.gap) - f64::from(layout.size.height)).max(0.0))
    }
}
