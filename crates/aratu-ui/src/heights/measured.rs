mod deltas;

use deltas::Deltas;

#[derive(Debug, PartialEq)]
pub(crate) struct Measured {
    estimate: f64,
    deltas: Deltas,
}

impl Measured {
    pub(crate) fn new(count: usize, estimate: f32) -> Self {
        Self {
            estimate: f64::from(estimate),
            deltas: Deltas::new(count),
        }
    }

    pub(crate) fn count(&self) -> usize {
        self.deltas.count()
    }

    pub(crate) fn resize(&mut self, count: usize) {
        self.deltas.resize(count);
    }

    /// The same heights for `count` rows, of which some are known to be `kept`, by the index each
    /// had and the one it has, in order of the former. What is past them goes along with the last,
    /// and what is before them with the first.
    pub(crate) fn carried(&self, count: usize, kept: &[(usize, usize)]) -> Self {
        let mut carried = Self {
            estimate: self.estimate,
            deltas: Deltas::new(count),
        };
        let (Some(first), Some(last)) = (kept.first(), kept.last()) else {
            return carried;
        };
        self.deltas.each(&mut |index, delta| {
            let there = match kept.binary_search_by_key(&index, |(before, _)| *before) {
                Ok(at) => Some(kept[at].1),
                Err(0) => (first.1 + index).checked_sub(first.0),
                Err(at) if at == kept.len() => Some(last.1 + (index - last.0)),
                Err(_) => None,
            };
            if let Some(there) = there.filter(|there| *there < count) {
                carried.set(there, (self.estimate + delta) as f32);
            }
        });
        carried
    }

    pub(crate) fn clear(&mut self) {
        self.deltas.clear();
    }

    pub(crate) fn set(&mut self, index: usize, height: f32) -> bool {
        self.deltas.set(index, height, self.estimate)
    }

    pub(crate) fn offset(&self, index: usize, gap: f32) -> f64 {
        index as f64 * (self.estimate + f64::from(gap)) + self.deltas.prefix(index)
    }

    pub(crate) fn row_at(&self, top: f64, gap: f32) -> usize {
        if top <= 0.0 {
            return 0;
        }
        let pitch = self.estimate + f64::from(gap);
        if self.deltas.is_empty() {
            ((top / pitch).floor() as usize).min(self.count())
        } else {
            self.deltas.bound(top, pitch, true)
        }
    }

    pub(crate) fn visible(&self, top: f64, bottom: f64, gap: f32) -> (usize, usize) {
        let pitch = self.estimate + f64::from(gap);
        let count = self.count();
        let last = if self.deltas.is_empty() {
            ((bottom / pitch).ceil() as usize).min(count)
        } else if bottom > 0.0 {
            self.deltas
                .bound(bottom, pitch, false)
                .saturating_add(1)
                .min(count)
        } else {
            0
        };
        (self.row_at(top, gap), last)
    }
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
    fn heights_go_with_the_rows_they_are_of() {
        let heights = |count: usize| {
            let mut measured = Measured::new(count, 10.0);
            for index in 0..count {
                measured.set(index, 10.0 + index as f32);
            }
            measured
        };
        let told = |measured: &Measured| -> Vec<f64> {
            let ends = (0..=measured.count()).map(|index| measured.offset(index, 0.0));
            let ends: Vec<f64> = ends.collect();
            ends.windows(2).map(|ends| ends[1] - ends[0]).collect()
        };
        let one_left = heights(200).carried(199, &[(70, 70), (71, 71), (73, 72), (74, 73)]);
        let mut expected: Vec<f64> = (0..200).map(|index| 10.0 + f64::from(index)).collect();
        expected.remove(72);
        assert_eq!(told(&one_left), expected);

        let two_came = heights(100).carried(102, &[(3, 5), (4, 6)]);
        let mut expected: Vec<f64> = (0..100).map(|index| 10.0 + f64::from(index)).collect();
        expected.splice(0..0, [10.0, 10.0]);
        assert_eq!(told(&two_came), expected);
        assert_eq!(told(&heights(3).carried(4, &[])), [10.0; 4]);
    }

    #[test]
    fn regrowing_preserves_only_the_measurements_that_survived_shrinkage() {
        for count in [0, 1, 63, 64, 65, 95, 127, 128, 129, 161, 255, 256, 257] {
            let mut measured = Measured::new(270, 10.0);
            for index in 0..270 {
                measured.set(index, 11.0);
            }
            measured.resize(count);
            measured.resize(900);
            for index in 0..=900 {
                let expected = index * 10 + index.min(count);
                assert_eq!(measured.offset(index, 0.0), expected as f64);
            }
        }
    }

    #[test]
    fn sparse_search_matches_supplied_heights_at_block_edges() {
        let count = 1_003;
        let mut heights = vec![24.0; count];
        let mut measured = Measured::new(count, 24.0);
        for index in [0, 4, 63, 64, 65, 255, 256, 321, 463, 911, count - 1] {
            let height = if index.is_multiple_of(2) { 33.0 } else { 15.0 };
            heights[index] = height;
            measured.set(index, height);
        }
        let reference = Heights::variable(heights);
        let gap = 2.25;
        for index in 0..=count {
            let start = reference.offset(index, gap);
            assert_eq!(measured.offset(index, gap), start);
            for top in [start - 0.25, start, start + 0.25] {
                for viewport in [0.0, 0.25, 50.0] {
                    let bottom = top + viewport;
                    assert_eq!(
                        measured.visible(top, bottom, gap),
                        reference.visible(top, bottom, gap),
                        "index {index}, top {top}, bottom {bottom}"
                    );
                }
            }
        }
    }
}
