//! The heights and offsets of the rows of a list. Each has a line of its own, or shares one with others.

pub(crate) mod cells;
pub(crate) mod measured;
mod of_lines;

use std::rc::Rc;

use cells::{Cells, Columns, Span};
use measured::MeasuredHeights;
use of_lines::LineHeights;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Heights {
    lines: LineHeights,
    cells: Option<Box<Cells>>,
    headers: Option<Rc<[usize]>>,
}

impl Heights {
    pub(crate) fn uniform(count: usize, height: f32) -> Self {
        Self::of(LineHeights::Uniform { count, height })
    }

    pub(crate) fn variable(heights: Vec<f32>) -> Self {
        Self::of(LineHeights::variable(heights.into_iter()))
    }

    pub(crate) fn measured(count: usize, estimate: f32) -> Self {
        Self::of(LineHeights::Measured(MeasuredHeights::new(count, estimate)))
    }

    pub(crate) fn unknown(count: usize) -> Self {
        Self::of(LineHeights::Measured(MeasuredHeights::unknown(count)))
    }

    fn of(lines: LineHeights) -> Self {
        Self {
            lines,
            cells: None,
            headers: None,
        }
    }

    pub(crate) fn in_columns(mut self, columns: Columns) -> Self {
        self.cells = Some(Box::new(Cells::new(&self.lines, columns)));
        self.divide();
        self
    }

    pub(crate) fn with_headers(mut self, headers: Rc<[usize]>) -> Self {
        self.headers = Some(headers);
        self.divide();
        self
    }

    fn divide(&mut self) {
        if let Some(cells) = &mut self.cells {
            cells.divide(self.headers.as_deref().unwrap_or_default(), &mut self.lines);
        }
    }

    pub(crate) fn headers(&self) -> &[usize] {
        self.headers.as_deref().unwrap_or_default()
    }

    pub(crate) fn is_grid(&self) -> bool {
        self.cells.is_some()
    }

    pub(crate) fn columns(&self) -> usize {
        self.cells.as_ref().map_or(1, |cells| cells.columns)
    }

    pub(crate) fn fit(&mut self, breadth: f32, gap: f32) -> bool {
        let cells = self.cells.as_mut();
        let is_other = cells.is_some_and(|cells| cells.fit(breadth, gap));
        if is_other {
            self.divide();
        }
        is_other
    }

    pub(crate) fn is_measured(&self) -> bool {
        matches!(self.lines, LineHeights::Measured(_))
    }

    pub(crate) fn measured_lines(&mut self) -> Option<&mut MeasuredHeights> {
        match &mut self.lines {
            LineHeights::Measured(measured) => Some(measured),
            _ => None,
        }
    }

    pub(crate) fn goes_on_as(&self, new: &Self) -> bool {
        let asked = |heights: &Self| heights.cells.as_ref().map(|cells| cells.asked);
        self.is_measured() && new.is_measured() && asked(self) == asked(new)
    }

    pub(crate) fn is_of_as_many_as(&self, new: &Self) -> bool {
        self.count() == new.count() && self.headers == new.headers
    }

    pub(crate) fn go_on_as(&mut self, new: &Self) {
        let lines = self.take_rows_of(Some(new));
        if let Some(measured) = self.measured_lines() {
            measured.resize(lines);
        }
    }

    fn take_rows_of(&mut self, new: Option<&Self>) -> usize {
        let Some(new) = new else {
            return self.lines.count();
        };
        self.headers.clone_from(&new.headers);
        let Some((cells, new)) = self.cells.as_mut().zip(new.cells.as_ref()) else {
            return new.count();
        };
        let headers = self.headers.as_deref().unwrap_or_default();
        (cells.methods.take_cells_of)(cells, new, headers)
    }

    // What was measured goes with the rows that were kept, each with its place before and now.
    pub(crate) fn remap_measured(&mut self, new: Option<&Self>, kept: &[(usize, usize)]) {
        if let Some(cells) = &self.cells {
            return (cells.methods.remap_measured)(self, new, kept);
        }
        let count = self.take_rows_of(new);
        if let Some(measured) = self.measured_lines() {
            *measured = measured.remapped(count, kept);
        }
    }

    pub(crate) fn count(&self) -> usize {
        match &self.cells {
            None => self.lines.count(),
            Some(cells) => cells.count(),
        }
    }

    pub(crate) fn count_lines(&self) -> usize {
        self.lines.count()
    }

    pub(crate) fn line_of(&self, index: usize) -> usize {
        match &self.cells {
            None => index,
            Some(cells) => (cells.methods.place_of)(cells, self.headers(), index).0,
        }
    }

    pub(crate) fn span_of(&self, index: usize) -> Span {
        match &self.cells {
            None => Span::WholeLine,
            Some(cells) => (cells.methods.place_of)(cells, self.headers(), index).1,
        }
    }

    pub(crate) fn height(&self, index: usize) -> f32 {
        self.lines.height(self.line_of(index))
    }

    pub(crate) fn offset(&self, index: usize, gap: f32) -> f64 {
        self.lines.offset(self.line_of(index), gap)
    }

    // Returns where a row starts after `base`, and its height, in whole pixels. A row ends where the
    // next one starts, so rows of 48.3 pixels are not all as tall.
    pub(crate) fn place(&self, index: usize, gap: f32, base: f64, scale: f32) -> (f32, f32) {
        self.lines.place(self.line_of(index), gap, base, scale)
    }

    pub(crate) fn extent(&self, gap: f32) -> f64 {
        self.lines.extent(gap)
    }

    pub(crate) fn visible(&self, top: f64, bottom: f64, gap: f32) -> (usize, usize) {
        let lines = self.lines.visible(top, bottom, gap);
        match &self.cells {
            None => lines,
            Some(cells) => (cells.methods.in_lines)(cells, self.headers(), lines),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_and_indexed_windows_agree_at_every_boundary() {
        let fixed = Heights::uniform(12, 12.5);
        let indexed = Heights::variable(vec![12.5; 12]);
        for point in -100..800 {
            let y = f64::from(point) * 0.25;
            assert_eq!(
                fixed.visible(y, y + 29.0, 2.0),
                indexed.visible(y, y + 29.0, 2.0)
            );
        }
    }

    #[test]
    fn gaps_stop_at_the_last_row() {
        let rows = Heights::variable(vec![10.0, 40.0, 20.0]);
        assert_eq!(rows.offset(2, 3.0), 56.0);
        assert_eq!(rows.extent(3.0), 76.0);
        assert_eq!(rows.visible(13.0, 56.0, 3.0), (1, 2));
        assert_eq!(Heights::variable(vec![]).extent(4.0), 0.0);
    }

    #[test]
    fn rows_that_are_not_whole_pixels_leave_none_between_them() {
        let rows = Heights::uniform(200, 18.4);
        let mut end = 0.0;
        for index in 0..200 {
            let (top, height) = rows.place(index, 0.0, 0.0, 2.625);
            assert!((top - end).abs() < 0.001, "row {index}");
            let pixels = height * 2.625;
            assert!((pixels - 48.0).abs() < 0.01 || (pixels - 49.0).abs() < 0.01);
            end = top + height;
        }
    }

    #[test]
    #[should_panic(expected = "positive and finite")]
    fn invalid_heights_cannot_break_offset_order() {
        Heights::variable(vec![1.0, f32::NAN]);
    }
}
