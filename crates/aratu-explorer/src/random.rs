//! Numbers that follow from a seed.

#[derive(Clone, Debug)]
pub(crate) struct Random(u64);

impl Random {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    pub(crate) fn part(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1_u32 << 24) as f32
    }

    // Returns the place of one of them, more often of one with a larger weight.
    pub(crate) fn weighted(&mut self, weights: &[f32]) -> Option<usize> {
        let mut left = self.part() * weights.iter().sum::<f32>();
        let is_it = |weight: &f32| {
            left -= weight;
            left < 0.0
        };
        let last = weights.len().checked_sub(1);
        weights.iter().position(is_it).or(last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_gives_the_same_numbers_each_time() {
        let [mut one, mut same, mut other] = [7, 7, 8].map(Random::new);
        let numbers = |random: &mut Random| (0..100).map(|_| random.part()).collect::<Vec<_>>();
        let first = numbers(&mut one);
        assert_eq!(first, numbers(&mut same));
        assert_ne!(first, numbers(&mut other));
        assert!(first.iter().all(|part| (0.0..1.0).contains(part)));
    }

    #[test]
    fn a_larger_weight_is_chosen_more_often() {
        let mut random = Random::new(1);
        let mut counts = [0; 3];
        for _ in 0..1_000 {
            counts[random.weighted(&[1.0, 0.0, 3.0]).expect("one of them")] += 1;
        }
        assert_eq!(counts[1], 0);
        assert!((700..800).contains(&counts[2]), "{counts:?}");
        assert_eq!(random.weighted(&[]), None);
    }
}
