//! The heights of lines, one after another: told for all, told for each, or measured once they are there.

use super::measured::MeasuredHeights;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum LineHeights {
    Uniform { count: usize, height: f32 },
    Variable(Vec<f64>),
    Measured(MeasuredHeights),
}

impl Default for LineHeights {
    fn default() -> Self {
        Self::Variable(Vec::new())
    }
}

impl LineHeights {
    pub(super) fn variable(heights: impl ExactSizeIterator<Item = f32>) -> Self {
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

    pub(super) fn count(&self) -> usize {
        match self {
            Self::Uniform { count, .. } => *count,
            Self::Variable(ends) => ends.len(),
            Self::Measured(measured) => measured.count(),
        }
    }

    pub(super) fn height(&self, index: usize) -> f32 {
        match self {
            Self::Uniform { height, .. } => *height,
            Self::Variable(ends) => (ends[index] - prefix(ends, index)) as f32,
            Self::Measured(measured) => {
                (measured.offset(index + 1, 0.0) - measured.offset(index, 0.0)) as f32
            }
        }
    }

    pub(super) fn offset(&self, index: usize, gap: f32) -> f64 {
        match self {
            Self::Uniform { height, .. } => index as f64 * (f64::from(*height) + f64::from(gap)),
            Self::Variable(ends) => prefix(ends, index) + index as f64 * f64::from(gap),
            Self::Measured(measured) => measured.offset(index, gap),
        }
    }

    pub(super) fn place(&self, index: usize, gap: f32, base: f64, scale: f32) -> (f32, f32) {
        let scale = f64::from(scale);
        let edge = |at: f64| (at * scale).round() / scale;
        let top = self.offset(index, gap) - base;
        let bottom = top + f64::from(self.height(index));
        (edge(top) as f32, (edge(bottom) - edge(top)) as f32)
    }

    pub(super) fn extent(&self, gap: f32) -> f64 {
        (self.offset(self.count(), gap) - f64::from(gap)).max(0.0)
    }

    pub(super) fn visible(&self, top: f64, bottom: f64, gap: f32) -> (usize, usize) {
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
