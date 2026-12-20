#[derive(Debug, PartialEq)]
pub(crate) struct Measured {
    count: usize,
    estimate: f64,
    deltas: Vec<f64>,
}

impl Measured {
    pub(crate) fn new(count: usize, estimate: f32) -> Self {
        Self {
            count,
            estimate: f64::from(estimate),
            deltas: Vec::new(),
        }
    }

    pub(crate) fn count(&self) -> usize {
        self.count
    }

    pub(crate) fn resize(&mut self, count: usize) {
        let old_count = std::mem::replace(&mut self.count, count);
        if self.deltas.is_empty() || old_count == count {
            return;
        }
        if count < old_count {
            self.deltas.truncate(count);
            return;
        }
        let total = self.delta(old_count);
        self.deltas.resize(count, 0.0);
        let mut end = old_count + 1;
        while end <= count {
            let start = end & (end - 1);
            if start < old_count {
                self.deltas[end - 1] = total - self.delta(start);
            }
            end = next(end);
        }
    }

    pub(crate) fn clear(&mut self) {
        self.deltas.clear();
    }

    pub(crate) fn set(&mut self, index: usize, height: f32) -> bool {
        let old = self.estimate + self.delta(index + 1) - self.delta(index);
        if old as f32 == height {
            return false;
        }
        let change = f64::from(height) - old;
        if self.deltas.is_empty() {
            self.deltas.resize(self.count, 0.0);
        }
        let mut end = index + 1;
        while end <= self.count {
            self.deltas[end - 1] += change;
            end = next(end);
        }
        true
    }

    fn delta(&self, mut end: usize) -> f64 {
        let mut sum = 0.0;
        if !self.deltas.is_empty() {
            while end != 0 {
                sum += self.deltas[end - 1];
                end &= end - 1;
            }
        }
        sum
    }

    pub(crate) fn offset(&self, index: usize, gap: f32) -> f64 {
        index as f64 * (self.estimate + f64::from(gap)) + self.delta(index)
    }

    pub(crate) fn visible(&self, top: f64, bottom: f64, gap: f32) -> (usize, usize) {
        let pitch = self.estimate + f64::from(gap);
        if self.deltas.is_empty() {
            return (
                ((top / pitch).floor() as usize).min(self.count),
                ((bottom / pitch).ceil() as usize).min(self.count),
            );
        }
        let first = self.bound(top, pitch, true);
        let last = if bottom > 0.0 {
            self.bound(bottom, pitch, false)
                .saturating_add(1)
                .min(self.count)
        } else {
            0
        };
        (first, last)
    }

    fn bound(&self, point: f64, pitch: f64, inclusive: bool) -> usize {
        let (mut index, mut delta) = (0, 0.0);
        let mut step = 1 << self.count.ilog2();
        while step > 0 {
            let end = index + step;
            if end <= self.count {
                let sum = delta + self.deltas[end - 1];
                let offset = end as f64 * pitch + sum;
                if offset < point || (inclusive && offset == point) {
                    (index, delta) = (end, sum);
                }
            }
            step >>= 1;
        }
        index
    }
}

fn next(end: usize) -> usize {
    end + (end & end.wrapping_neg())
}

#[cfg(test)]
mod tests {
    use super::Measured;
    use crate::heights::Heights;

    #[test]
    fn prefix_search_matches_static_offsets_across_gaps() {
        let heights = [1.0, 50.0, 28.25, 12.5, 14.0, 8.0, 3.0, 30.0, 60.0];
        let mut measured = Measured::new(heights.len(), 15.0);
        for (index, height) in heights.into_iter().enumerate() {
            assert!(measured.set(index, height));
            assert!(!measured.set(index, height));
        }
        let supplied = Heights::variable(heights.into());
        for points in -10..1000 {
            let top = f64::from(points) * 0.25;
            assert_eq!(
                measured.visible(top, top + 30.0, 1.5),
                supplied.visible(top, top + 30.0, 1.5)
            );
        }
    }

    #[test]
    fn regrowing_preserves_only_the_measurements_that_survived_shrinkage() {
        for count in 1..36 {
            let mut measured = Measured::new(40, 10.0);
            for index in 0..40 {
                measured.set(index, 11.0);
            }
            measured.resize(count);
            measured.resize(70);
            for index in 0..=70 {
                let expected = index * 10 + index.min(count);
                assert_eq!(measured.offset(index, 0.0), expected as f64);
            }
        }
    }
}
