//! The free slots of a store, one bit each, so that the first one past another is found at once.

use std::ops::Range;

const BITS: usize = u64::BITS as usize;

pub(crate) struct FreeSlots {
    words: Vec<u64>,
    count: usize,
    known_empty: Range<usize>,
}

impl FreeSlots {
    pub(crate) const fn new() -> Self {
        Self {
            words: Vec::new(),
            count: 0,
            known_empty: 0..0,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub(crate) fn bytes(&self) -> usize {
        self.words.capacity() * size_of::<u64>()
    }

    pub(crate) fn add(&mut self, slot: usize) {
        let word = slot / BITS;
        if word >= self.words.len() {
            self.words.resize(word + 1, 0);
        }
        self.words[word] |= 1 << (slot % BITS);
        self.count += 1;
        if self.known_empty.contains(&word) {
            self.known_empty = word + 1..self.known_empty.end;
        }
    }

    pub(crate) fn take_from(&mut self, from: usize) -> Option<usize> {
        if self.is_empty() {
            return None;
        }
        let first = from / BITS;
        let past = u64::MAX << (from % BITS);
        let own = self.words.get(first).map_or(0, |word| word & past);
        let (word, free) = if own == 0 {
            self.next_word(first + 1)?
        } else {
            (first, own)
        };
        let bit = free.trailing_zeros() as usize;
        self.words[word] &= !(1 << bit);
        self.count -= 1;
        Some(word * BITS + bit)
    }

    fn next_word(&mut self, first: usize) -> Option<(usize, u64)> {
        let mut at = first;
        let found = loop {
            if self.known_empty.contains(&at) {
                at = self.known_empty.end;
            }
            match self.words.get(at) {
                Some(0) => at += 1,
                Some(word) => break Some((at, *word)),
                None => break None,
            }
        };
        let touches = first <= self.known_empty.end && self.known_empty.start <= at;
        self.known_empty = if touches && !self.known_empty.is_empty() {
            first.min(self.known_empty.start)..at.max(self.known_empty.end)
        } else {
            first..at
        };
        found
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn the_first_free_slot_past_another_is_the_one_that_a_sorted_set_finds() {
        for seed in 0..40_u32 {
            let mut state = seed;
            let mut below = |limit: usize| {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (state >> 16) as usize % limit
            };
            let (mut free, mut model) = (FreeSlots::new(), BTreeSet::new());
            for _ in 0..3_000 {
                if below(5) < 2 {
                    let slot = below(4_000);
                    if model.insert(slot) {
                        free.add(slot);
                    }
                } else {
                    let from = below(2) * below(4_100);
                    let expected = model.range(from..).next().copied();
                    assert_eq!(free.take_from(from), expected, "seed {seed}, from {from}");
                    expected.map(|slot| model.remove(&slot));
                }
                assert_eq!(free.is_empty(), model.is_empty());
            }
        }
    }

    #[test]
    fn many_slots_past_the_same_one_are_not_searched_for_again() {
        let mut free = FreeSlots::new();
        (0..200_000).for_each(|slot| free.add(slot));
        for slot in 100..200_000 {
            assert_eq!(free.take_from(100), Some(slot));
            assert!(free.known_empty.end + 1 >= slot / BITS);
        }
    }
}
