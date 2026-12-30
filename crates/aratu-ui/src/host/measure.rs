//! What the rows of a list say of its size once they are laid out.

use aratu_layout::Length;

use super::Host;
use super::rows::sides_across;

impl Host {
    pub(super) fn measure_rows(&mut self) {
        for at in 0..self.panes.measured.len() {
            let index = self.panes.measured[at];
            if self.panes[index].across.is_some() {
                self.widen_to_rows(index);
            }
            self.measure_heights(index);
        }
    }

    fn measure_heights(&mut self, index: usize) {
        let Some(across) = self.breadth_of_rows(index) else {
            return;
        };
        let grid = self.panes[index].rows.as_ref().and_then(|rows| rows.grid);
        if let Some(grid) = grid {
            (grid.fit)(self, index, across);
        }
        let ends_elsewhere = self.ends_of_lines_and_copies(index);
        let pane = &mut self.panes[index];
        let (depth, axis) = (pane.anchor_depth(), pane.way.axis);
        let Some(rows) = &mut pane.rows else {
            return;
        };
        let measured = rows.measured_across.replace(across);
        let mut changed = measured.is_some_and(|before| before != across);
        let Some(heights) = rows.heights.measured_lines() else {
            return;
        };
        let [left, top, ..] = self.nodes.tree.rect(rows.spacer);
        let above = axis.component(left, top);
        let anchor = pane.way.scrolled - f64::from(above) + depth;
        let anchored_row = heights.row_at(anchor, rows.gap);
        let old_offset = heights.offset(anchored_row, rows.gap);
        if changed {
            heights.clear();
        }
        let count = heights.count();
        let own_lines = rows.mounted.iter().filter(|_| grid.is_none());
        let ends = own_lines.filter_map(|row| {
            let end = self.nodes.end_along(row.node, axis)?;
            (row.shown_index < count).then_some((row.shown_index, end))
        });
        for (row, end) in ends {
            changed |= heights.set(row, end);
        }
        for (line, end) in ends_elsewhere {
            changed |= line < count && heights.set(line, end);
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

    fn ends_of_lines_and_copies(&self, index: usize) -> Vec<(usize, f32)> {
        let rows = self.panes[index].rows.as_ref();
        let measured = rows.filter(|rows| rows.heights.is_measured());
        let mut ends = Vec::new();
        if let Some(grid) = measured.and_then(|rows| rows.grid) {
            (grid.tell_ends_of_lines)(self, index, &mut ends);
        }
        if let Some(sticky) = measured.and_then(|rows| rows.sticky) {
            (sticky.tell_ends_of_copies)(self, index, &mut ends);
        }
        ends
    }

    // What the heights of the rows depend on. That of the list, if its rows may be wider.
    fn breadth_of_rows(&self, index: usize) -> Option<f32> {
        let pane = &self.panes[index];
        let list = pane.node.filter(|_| pane.across.is_some());
        let around = list.or(pane.rows.as_ref().map(|rows| rows.spacer))?;
        let [.., width, height] = self.nodes.tree.rect(around);
        let breadth = pane.way.axis.component(height, width);
        (breadth > 0.0).then_some(breadth)
    }

    // All rows are as wide as the widest that was in sight since the list has its width, or as tall as
    // the tallest if they are side by side.
    fn widen_to_rows(&mut self, index: usize) {
        let breadth = self.breadth_of_rows(index);
        let across = self.panes[index].way.axis.other();
        let Some(rows) = &mut self.panes[index].rows else {
            return;
        };
        let is_new = rows.widened_for != breadth || rows.mounted.is_empty();
        rows.widened_for = breadth;
        let (spacer, tree) = (rows.spacer, &self.nodes.tree);
        let [.., width, height] = tree.rect(spacer);
        let ends = rows.mounted.iter().map(|row| {
            let [right, bottom] = tree.end(row.node);
            across.component(right, bottom)
        });
        let widest = ends.fold(0.0, f32::max);
        let (_, least) = sides_across(across.other());
        let mut style = tree.style(spacer);
        if is_new && style.length(least) != Length::Auto {
            style.set(least, Length::Auto);
        } else if widest > across.component(width, height) {
            style.set(least, Length::Points(widest));
        }
        self.set_layout_style(spacer, style);
    }

    pub(super) fn measured_overflow(&self, pane: usize, node: usize) -> Option<f64> {
        let rows = self.panes[pane].rows.as_ref()?;
        if !rows.heights.is_measured() {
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
