//! The heights and offsets of the rows of a list, and which of them are headers.

pub(crate) mod measured;
mod of_lines;

use std::rc::Rc;

use measured::MeasuredHeights;
use of_lines::LineHeights;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Heights {
    lines: LineHeights,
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

    fn of(lines: LineHeights) -> Self {
        Self {
            lines,
            headers: None,
        }
    }

    pub(crate) fn with_headers(mut self, headers: Rc<[usize]>) -> Self {
        self.headers = Some(headers);
        self
    }

    pub(crate) fn headers(&self) -> &[usize] {
        self.headers.as_deref().unwrap_or_default()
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
        self.is_measured() && new.is_measured()
    }

    pub(crate) fn is_of_as_many_as(&self, new: &Self) -> bool {
        self.count() == new.count() && self.headers == new.headers
    }

    pub(crate) fn go_on_as(&mut self, new: &Self) {
        self.headers.clone_from(&new.headers);
        if let Some(measured) = self.measured_lines() {
            measured.resize(new.count());
        }
    }

    // What was measured goes with the rows that were kept, each with its place before and now.
    pub(crate) fn remap_measured(&mut self, new: Option<&Self>, kept: &[(usize, usize)]) {
        let count = new.map_or(self.count(), Self::count);
        if let Some(new) = new {
            self.headers.clone_from(&new.headers);
        }
        if let Some(measured) = self.measured_lines() {
            *measured = measured.remapped(count, kept);
        }
    }

    pub(crate) fn count(&self) -> usize {
        self.lines.count()
    }

    pub(crate) fn height(&self, index: usize) -> f32 {
        self.lines.height(index)
    }

    pub(crate) fn offset(&self, index: usize, gap: f32) -> f64 {
        self.lines.offset(index, gap)
    }

    // Returns where a row starts after `base`, and its height, in whole pixels. A row ends where the
    // next one starts, so rows of 48.3 pixels are not all as tall.
    pub(crate) fn place(&self, index: usize, gap: f32, base: f64, scale: f32) -> (f32, f32) {
        self.lines.place(index, gap, base, scale)
    }

    pub(crate) fn extent(&self, gap: f32) -> f64 {
        self.lines.extent(gap)
    }

    pub(crate) fn visible(&self, top: f64, bottom: f64, gap: f32) -> (usize, usize) {
        self.lines.visible(top, bottom, gap)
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
