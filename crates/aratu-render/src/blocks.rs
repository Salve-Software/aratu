//! Parts of large blocks, each back in its block once dropped.

use std::ops::{Deref, Range};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// What is free of a length, as ranges in order that never touch.
struct Free(Vec<Range<u64>>);

impl Free {
    fn new(length: u64) -> Self {
        Self(std::iter::once(0..length).collect())
    }

    /// Takes `length` units from a multiple of `align`, out of the smallest range they fit in.
    fn take(&mut self, length: u64, align: u64) -> Option<u64> {
        let fits = |range: &Range<u64>| range.start.next_multiple_of(align) + length <= range.end;
        let (at, _) = (self.0.iter().enumerate())
            .filter(|(_, range)| fits(range))
            .min_by_key(|(_, range)| range.end - range.start)?;
        let Range { start, end } = self.0[at].clone();
        let taken = start.next_multiple_of(align);
        let left = [start..taken, taken + length..end];
        self.0
            .splice(at..=at, left.into_iter().filter(|range| !range.is_empty()));
        Some(taken)
    }

    /// Gives back what `take` gave, joined with what is free on either side.
    fn give(&mut self, given: Range<u64>) {
        let at = self.0.partition_point(|range| range.end < given.start);
        let after = self.0.partition_point(|range| range.start <= given.end);
        let joined = self.0[at..after].iter().fold(given, |all, range| {
            all.start.min(range.start)..all.end.max(range.end)
        });
        self.0.splice(at..after, [joined]);
    }
}

struct Block<T> {
    whole: T,
    length: u64,
    free: Mutex<Free>,
}

impl<T> Block<T> {
    fn free(&self) -> MutexGuard<'_, Free> {
        self.free.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A run of units of a block, which goes back to it when dropped.
pub struct Part<T> {
    block: Arc<Block<T>>,
    start: u64,
    length: u64,
}

impl<T> Part<T> {
    pub fn start(&self) -> u64 {
        self.start
    }

    pub fn length(&self) -> u64 {
        self.length
    }

    /// Units of the whole block it is in.
    pub fn block_length(&self) -> u64 {
        self.block.length
    }
}

impl<T> Deref for Part<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.block.whole
    }
}

impl<T> Drop for Part<T> {
    fn drop(&mut self) {
        let given = self.start..self.start + self.length;
        self.block.free().give(given);
    }
}

/// Blocks made as parts are asked for, and gone with their parts but for one to spare.
pub struct Blocks<T> {
    blocks: Vec<Arc<Block<T>>>,
    spared: u64,
}

impl<T> Blocks<T> {
    /// Keeps an empty block for the next part, if it is no longer than `spared`.
    pub fn sparing(spared: u64) -> Self {
        Self {
            blocks: Vec::new(),
            spared,
        }
    }

    /// `length` units of a block that `suits`, or of a new one: what `make` gives, and its length.
    pub fn part<E>(
        &mut self,
        length: u64,
        align: u64,
        suits: impl Fn(&T) -> bool,
        make: impl FnOnce(usize) -> Result<(T, u64), E>,
    ) -> Result<Part<T>, E> {
        for block in &self.blocks {
            if suits(&block.whole)
                && let Some(start) = block.free().take(length, align)
            {
                return Ok(Part {
                    block: Arc::clone(block),
                    start,
                    length,
                });
            }
        }
        self.trim();
        let (whole, whole_length) = make(self.blocks.len())?;
        let mut free = Free::new(whole_length);
        let start = free.take(length, align);
        let block = Arc::new(Block {
            whole,
            length: whole_length,
            free: Mutex::new(free),
        });
        self.blocks.push(Arc::clone(&block));
        Ok(Part {
            block,
            start: start.expect("a new block holds what it was made for"),
            length,
        })
    }

    /// How many blocks there are, in use or not.
    pub fn count(&self) -> usize {
        self.blocks.len()
    }

    /// Units of every block held, in use or not.
    pub fn units(&self) -> u64 {
        self.blocks.iter().map(|block| block.length).sum()
    }

    /// Lets go of every block no part is left of.
    pub fn release(&mut self) {
        self.blocks.retain(|block| Arc::strong_count(block) > 1);
    }

    /// Lets go of the blocks no part is left of, but for one to spare.
    pub fn trim(&mut self) {
        let mut spare = true;
        self.blocks.retain(|block| {
            let empty = Arc::strong_count(block) == 1;
            !empty || (block.length <= self.spared && std::mem::take(&mut spare))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(blocks: &mut Blocks<u64>, length: u64) -> Part<u64> {
        let made = blocks.part(
            length,
            1,
            |_| true,
            |count| Ok::<_, ()>((count as u64, 100)),
        );
        made.expect("making a block never fails here")
    }

    #[test]
    fn parts_share_a_block_until_it_is_full() {
        let mut blocks = Blocks::sparing(0);
        let first = part(&mut blocks, 60);
        let second = part(&mut blocks, 40);
        let third = part(&mut blocks, 1);

        assert_eq!((*first, first.start()), (0, 0));
        assert_eq!((*second, second.start()), (0, 60));
        assert_eq!((*third, third.start()), (1, 0), "in a block of its own");
        assert_eq!(
            [first, second, third].map(|part| part.length()),
            [60, 40, 1]
        );
    }

    #[test]
    fn a_dropped_part_is_given_out_again() {
        let mut blocks = Blocks::sparing(0);
        let _low = part(&mut blocks, 30);
        let middle = part(&mut blocks, 40);
        let _high = part(&mut blocks, 30);
        drop(middle);

        let again = part(&mut blocks, 40);
        assert_eq!((*again, again.start()), (0, 30));
    }

    #[test]
    fn a_part_starts_on_a_multiple_of_its_alignment() {
        let mut blocks = Blocks::sparing(0);
        let _odd = part(&mut blocks, 3);
        let aligned = blocks.part(8, 16, |_| true, |_| Err("the first block has room"));
        assert_eq!(aligned.map(|part| part.start()), Ok(16));

        let between = part(&mut blocks, 13);
        assert_eq!(between.start(), 3, "what the alignment skipped is free");
    }

    #[test]
    fn a_block_that_does_not_suit_is_left_alone() {
        let mut blocks = Blocks::sparing(0);
        let _one = part(&mut blocks, 10);
        let other = blocks.part(10, 1, |whole| *whole == 7, |_| Ok::<_, ()>((7, 50)));
        assert_eq!(other.map(|part| *part), Ok(7));
    }

    #[test]
    fn empty_blocks_go_but_for_one_to_spare() {
        let mut blocks = Blocks::sparing(100);
        let parts = [90, 90, 90].map(|length| part(&mut blocks, length));
        assert_eq!(blocks.count(), 3);

        drop(parts);
        blocks.trim();
        assert_eq!(blocks.count(), 1);

        let mut strict = Blocks::sparing(99);
        drop(part(&mut strict, 1));
        strict.trim();
        assert_eq!(strict.count(), 0, "the block is longer than spared");
    }

    #[test]
    fn random_parts_never_overlap_and_leave_everything_free() {
        const LENGTH: u64 = 1_000;
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut random = move |below: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % below
        };
        let mut free = Free::new(LENGTH);
        let mut taken: Vec<Range<u64>> = Vec::new();
        for step in 0..20_000 {
            if random(5) < 3 {
                let (length, align) = (1 + random(60), 1 << random(5));
                if let Some(start) = free.take(length, align) {
                    let range = start..start + length;
                    assert!(start.is_multiple_of(align) && range.end <= LENGTH);
                    let apart =
                        |other: &Range<u64>| other.end <= range.start || range.end <= other.start;
                    assert!(taken.iter().all(apart), "step {step}: {range:?} is taken");
                    taken.push(range);
                }
            } else if !taken.is_empty() {
                let at = random(taken.len() as u64) as usize;
                free.give(taken.swap_remove(at));
            }
            let left: u64 = free.0.iter().map(|range| range.end - range.start).sum();
            let held: u64 = taken.iter().map(|range| range.end - range.start).sum();
            assert_eq!(left + held, LENGTH, "step {step}");
            let touching = free.0.windows(2).any(|pair| pair[0].end >= pair[1].start);
            assert!(!touching, "step {step}: free ranges touch");
        }
        taken.drain(..).for_each(|range| free.give(range));
        assert_eq!(free.0, std::iter::once(0..LENGTH).collect::<Vec<_>>());
    }
}
