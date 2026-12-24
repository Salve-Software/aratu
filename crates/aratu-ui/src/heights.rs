//! The heights and offsets of the rows of a list.

pub(crate) mod measured;

use measured::MeasuredHeights;

#[derive(Debug, PartialEq)]
pub(crate) enum Heights {
    Uniform { count: usize, height: f32 },
    Variable(Vec<f64>),
    Measured(MeasuredHeights),
}

impl Heights {
    pub(crate) fn variable(heights: Vec<f32>) -> Self {
        let mut sum = 0.0;
        let mut ends = Vec::with_capacity(heights.len());
        for height in heights {
            assert!(
                height.is_finite() && height > 0.0,
                "row heights must be positive and finite"
            );
            sum += f64::from(height);
            ends.push(sum);
        }
        Self::Variable(ends)
    }

    pub(crate) fn count(&self) -> usize {
        match self {
            Self::Uniform { count, .. } => *count,
            Self::Variable(ends) => ends.len(),
            Self::Measured(measured) => measured.count(),
        }
    }

    pub(crate) fn height(&self, index: usize) -> f32 {
        match self {
            Self::Uniform { height, .. } => *height,
            Self::Variable(ends) => (ends[index] - prefix(ends, index)) as f32,
            Self::Measured(measured) => {
                (measured.offset(index + 1, 0.0) - measured.offset(index, 0.0)) as f32
            }
        }
    }

    pub(crate) fn offset(&self, index: usize, gap: f32) -> f64 {
        match self {
            Self::Uniform { height, .. } => index as f64 * (f64::from(*height) + f64::from(gap)),
            Self::Variable(ends) => prefix(ends, index) + index as f64 * f64::from(gap),
            Self::Measured(measured) => measured.offset(index, gap),
        }
    }

    // Returns where a row starts after `base`, and its height, in whole pixels. A row ends where the
    // next one starts, so rows of 48.3 pixels are not all as tall.
    pub(crate) fn place(&self, index: usize, gap: f32, base: f64, scale: f32) -> (f32, f32) {
        let scale = f64::from(scale);
        let edge = |at: f64| (at * scale).round() / scale;
        let top = self.offset(index, gap) - base;
        let bottom = top + f64::from(self.height(index));
        (edge(top) as f32, (edge(bottom) - edge(top)) as f32)
    }

    pub(crate) fn extent(&self, gap: f32) -> f64 {
        (self.offset(self.count(), gap) - f64::from(gap)).max(0.0)
    }

    pub(crate) fn visible(&self, top: f64, bottom: f64, gap: f32) -> (usize, usize) {
        let count = self.count();
        if let Self::Uniform { height, .. } = self {
            let pitch = f64::from(*height) + f64::from(gap);
            let first = (top / pitch).floor() as usize;
            let last = (bottom / pitch).ceil() as usize;
            return (first.min(count), last.min(count));
        }
        if let Self::Measured(measured) = self {
            return measured.visible(top, bottom, gap);
        }
        let bound = |y: f64, inclusive: bool| {
            let (mut lo, mut hi) = (0, count);
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let edge = self.offset(mid + usize::from(inclusive), gap);
                if edge < y || (inclusive && edge == y) {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            lo
        };
        (bound(top, true), bound(bottom, false))
    }
}

fn prefix(ends: &[f64], count: usize) -> f64 {
    if count == 0 { 0.0 } else { ends[count - 1] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_and_indexed_windows_agree_at_every_boundary() {
        let fixed = Heights::Uniform {
            count: 12,
            height: 12.5,
        };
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
        let rows = Heights::Uniform {
            count: 200,
            height: 18.4,
        };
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
