//! The cells of a grid: as wide as its columns are, in lines as tall as the tallest of them.

use super::Host;
use super::rows::Rows;
use crate::heights::cells::{Share, Span};

// What a list does for its columns. Only one that has some names it, so that an app without a grid has
// none of it.
pub(crate) struct Grid {
    pub(super) fit: fn(&mut Host, usize, f32),
    pub(super) tell_ends_of_lines: fn(&Host, usize, &mut Vec<(usize, f32)>),
}

impl Grid {
    pub(crate) const OF_COLUMNS: Self = Self {
        fit: Host::fit_cells,
        tell_ends_of_lines: Host::tell_ends_of_lines,
    };
}

impl Rows {
    fn divide(&mut self, breadth: f32, scale: f32) -> bool {
        let has_other_lines = self.heights.fit(breadth, self.gap_across);
        let columns = self.heights.columns();
        let share = Share::new(columns, breadth, self.gap_across, scale);
        self.share = Some(share);
        let square = share.breadth_of(Span::Column(0));
        let lines = self.heights.measured_lines();
        has_other_lines | lines.is_some_and(|lines| lines.guess(square))
    }
}

impl Host {
    fn fit_cells(&mut self, index: usize, breadth: f32) {
        let scale = self.view.2;
        let Some(rows) = &mut self.panes[index].rows else {
            return;
        };
        let fits = |share: Share| (share.breadth, share.scale) == (breadth, scale);
        if rows.share.is_some_and(fits) {
            return;
        }
        rows.window = (0, 0);
        if rows.divide(breadth, scale) {
            self.resize_spacer(index);
        }
    }

    fn tell_ends_of_lines(&self, index: usize, lines: &mut Vec<(usize, f32)>) {
        let (axis, rows) = (self.panes[index].way.axis, self.panes[index].rows.iter());
        for (rows, row) in rows.flat_map(|rows| rows.mounted.iter().map(move |row| (rows, row))) {
            let Some(end) = self.nodes.end_along(row.node, axis) else {
                continue;
            };
            let line = rows.heights.line_of(row.shown_index);
            match lines.iter_mut().rfind(|(known, _)| *known == line) {
                Some((_, tallest)) => *tallest = tallest.max(end),
                None => lines.push((line, end)),
            }
        }
    }
}
