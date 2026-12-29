//! The free slots of a store, one bit each, so that the first one past another is found at once, and
//! so are many in a row.

use std::ops::Range;

const BITS: usize = u64::BITS as usize;
const MOST_SEARCHED: usize = 64 * BITS;

/// The free slots of a column.
#[derive(Default)]
pub struct FreeSlots {
    words: Vec<u64>,
    count: usize,
    known_empty: Range<usize>,
    searched: Vec<Searched>,
}

// There is no run of so many free slots before this one.
struct Searched {
    count: usize,
    until: usize,
}

impl FreeSlots {
    pub const fn new() -> Self {
        Self {
            words: Vec::new(),
            count: 0,
            known_empty: 0..0,
            searched: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn bytes(&self) -> usize {
        self.words.capacity() * size_of::<u64>()
    }

    pub fn contains(&self, slot: usize) -> bool {
        let word = self.words.get(slot / BITS);
        word.is_some_and(|word| word & 1 << (slot % BITS) != 0)
    }

    #[inline]
    pub fn add(&mut self, slot: usize) {
        let word = slot / BITS;
        if word >= self.words.len() {
            self.reach(word + 1);
        }
        self.words[word] |= 1 << (slot % BITS);
        self.count += 1;
        if self.known_empty.contains(&word) {
            self.known_empty = word + 1..self.known_empty.end;
        }
        for Searched { count, until } in &mut self.searched {
            *until = (*until).min((slot + 1).saturating_sub(*count));
        }
    }

    #[cold]
    fn reach(&mut self, words: usize) {
        self.words.resize(words, 0);
    }

    /// Takes the first free slot from `from` on.
    pub fn take_from(&mut self, from: usize) -> Option<usize> {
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

    /// Takes so many free slots in a row, and returns the first. When there are many slots to look at,
    /// it goes on the next time from where it stopped.
    pub fn take_run(&mut self, count: usize) -> Option<usize> {
        let known = self.searched.iter().position(|run| run.count == count);
        let known = known.unwrap_or_else(|| {
            self.searched.push(Searched { count, until: 0 });
            self.searched.len() - 1
        });
        let from = self.searched[known].until;
        let (run, until) = self.search_run(count, from);
        self.searched[known].until = until;
        let first = run?;
        for slot in first..first + count {
            self.words[slot / BITS] &= !(1 << (slot % BITS));
        }
        self.count -= count;
        Some(first)
    }

    fn search_run(&self, count: usize, from: usize) -> (Option<usize>, usize) {
        let end = (self.words.len() * BITS).min(from + MOST_SEARCHED + count);
        let (mut first, mut at) = (from, from);
        while at < end {
            let rest = self.words[at / BITS] >> (at % BITS);
            let left = BITS - at % BITS;
            let free = (rest.trailing_ones() as usize).min(left);
            at += free;
            if at - first >= count {
                return (Some(first), first + count);
            }
            if free < left {
                at += ((rest >> free).trailing_zeros() as usize).min(left - free);
                first = at;
            }
        }
        (None, first)
    }

    /// Forgets the slots from `len` on.
    pub fn truncate(&mut self, len: usize) {
        self.words.truncate(len.div_ceil(BITS));
        if let Some(last) = self.words.get_mut(len / BITS) {
            *last &= !(u64::MAX << (len % BITS));
        }
        self.words.shrink_to_fit();
        self.count = self
            .words
            .iter()
            .map(|word| word.count_ones() as usize)
            .sum();
        self.known_empty = 0..0;
        self.searched.clear();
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
    fn a_run_is_the_first_that_a_sorted_set_has() {
        for seed in 0..60_u32 {
            let mut state = seed;
            let mut below = |limit: usize| {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (state >> 16) as usize % limit
            };
            let (mut free, mut model) = (FreeSlots::new(), BTreeSet::new());
            for _ in 0..2_000 {
                match below(8) {
                    0..4 => {
                        let slot = below(600);
                        if model.insert(slot) {
                            free.add(slot);
                        }
                    }
                    4 => {
                        let slot = free.take_from(below(700));
                        slot.map(|slot| model.remove(&slot));
                    }
                    5 if below(20) == 0 => {
                        let len = below(700);
                        free.truncate(len);
                        model.retain(|slot| *slot < len);
                    }
                    _ => {
                        let count = 1 + below(9) * below(12);
                        let is_run =
                            |from: &usize| (*from..from + count).all(|at| model.contains(&at));
                        let expected = model.iter().copied().find(is_run);
                        assert_eq!(free.take_run(count), expected, "seed {seed}, {count} slots");
                        if let Some(first) = expected {
                            model.retain(|slot| !(first..first + count).contains(slot));
                        }
                    }
                }
                assert_eq!(free.len(), model.len());
            }
            assert!((0..700).all(|slot| free.contains(slot) == model.contains(&slot)));
        }
    }

    #[test]
    fn a_run_far_away_is_found_in_a_few_turns() {
        let mut free = FreeSlots::new();
        (0..200_000).step_by(2).for_each(|slot| free.add(slot));
        (200_000..200_007).for_each(|slot| free.add(slot));
        let turns = std::iter::repeat_with(|| free.take_run(7)).take_while(Option::is_none);
        assert!((10..100).contains(&turns.count()), "a part each time");
        assert!(!free.contains(200_006) && free.contains(199_998));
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
