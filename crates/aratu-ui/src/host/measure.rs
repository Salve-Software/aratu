use crate::heights::Heights;

use super::Host;

impl Host {
    pub(super) fn measure_rows(&mut self) {
        for at in 0..self.panes.measured.len() {
            let index = self.panes.measured[at];
            let pane = &mut self.panes[index];
            let Some(rows) = &mut pane.rows else {
                continue;
            };
            let Heights::Measured(heights) = &mut rows.heights else {
                continue;
            };
            let [_, above, width, _] = self.nodes.tree.rect(rows.spacer);
            if width <= 0.0 {
                continue;
            }
            let top = pane.scrolled - f64::from(above);
            let first = heights.row_at(top, rows.gap);
            let old_offset = heights.offset(first, rows.gap);
            let measured = rows.measured_width.replace(width);
            let mut changed = measured.is_some_and(|before| before != width);
            if changed {
                heights.clear();
            }
            for row in &rows.mounted {
                if row.shown_index < heights.count() {
                    let [_, _, _, height] = self.nodes.tree.rect(row.node);
                    if height.is_finite() {
                        changed |= heights.set(row.shown_index, height.max(1.0));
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
        let [_, above, ..] = self.nodes.tree.rect(rows.spacer);
        let [.., height] = self.nodes.tree.rect(node);
        let insets = f64::from(above) + f64::from(self.nodes.tree.style(node).padding[3]);
        Some((insets + rows.heights.extent(rows.gap) - f64::from(height)).max(0.0))
    }
}
