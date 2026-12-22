//! Suballocates large GPU buffers.

use std::ops::{Deref, Range};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

struct FreeRanges(Vec<Range<u64>>);

impl FreeRanges {
    fn new(length: u64) -> Self {
        Self(std::iter::once(0..length).collect())
    }

    fn allocate(&mut self, length: u64, align: u64) -> Option<u64> {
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

    fn free(&mut self, given: Range<u64>) {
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
    free: Mutex<FreeRanges>,
}

impl<T> Block<T> {
    fn free(&self) -> MutexGuard<'_, FreeRanges> {
        self.free.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A range of a block, returned to it when dropped.
pub struct Allocation<T> {
    block: Arc<Block<T>>,
    start: u64,
    length: u64,
}

impl<T> Allocation<T> {
    pub fn start(&self) -> u64 {
        self.start
    }

    pub fn length(&self) -> u64 {
        self.length
    }

    /// Returns the length of the whole block.
    pub fn block_length(&self) -> u64 {
        self.block.length
    }
}

impl<T> Deref for Allocation<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.block.whole
    }
}

impl<T> Drop for Allocation<T> {
    fn drop(&mut self) {
        let given = self.start..self.start + self.length;
        self.block.free().free(given);
    }
}

/// Allocates ranges from blocks that are created on demand and freed once empty.
pub struct BlockAllocator<T> {
    blocks: Vec<Arc<Block<T>>>,
    spared: u64,
}

impl<T> BlockAllocator<T> {
    /// Creates an allocator that keeps one empty block, if it is no longer than `spared`.
    pub fn with_spare(spared: u64) -> Self {
        Self {
            blocks: Vec::new(),
            spared,
        }
    }

    /// Allocates `length` units from a block that `suits`, or from a new one that `make` returns
    /// with its length.
    pub fn allocate<E>(
        &mut self,
        length: u64,
        align: u64,
        suits: impl Fn(&T) -> bool,
        make: impl FnOnce(usize) -> Result<(T, u64), E>,
    ) -> Result<Allocation<T>, E> {
        for block in &self.blocks {
            if suits(&block.whole)
                && let Some(start) = block.free().allocate(length, align)
            {
                return Ok(Allocation {
                    block: Arc::clone(block),
                    start,
                    length,
                });
            }
        }
        self.trim();
        let (whole, whole_length) = make(self.blocks.len())?;
        let mut free = FreeRanges::new(whole_length);
        let start = free.allocate(length, align);
        let block = Arc::new(Block {
            whole,
            length: whole_length,
            free: Mutex::new(free),
        });
        self.blocks.push(Arc::clone(&block));
        Ok(Allocation {
            block,
            start: start.expect("a new block holds what it was made for"),
            length,
        })
    }

    /// Returns the number of blocks, used or not.
    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    /// Returns the units held, used or not.
    pub fn capacity(&self) -> u64 {
        self.blocks.iter().map(|block| block.length).sum()
    }

    /// Frees every empty block.
    pub fn free_empty(&mut self) {
        self.blocks.retain(|block| Arc::strong_count(block) > 1);
    }

    /// Frees every empty block except the spare one.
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

    fn part(blocks: &mut BlockAllocator<u64>, length: u64) -> Allocation<u64> {
        let made = blocks.allocate(
            length,
            1,
            |_| true,
            |count| Ok::<_, ()>((count as u64, 100)),
        );
        made.expect("making a block never fails here")
    }

    #[test]
    fn parts_share_a_block_until_it_is_full() {
        let mut blocks = BlockAllocator::with_spare(0);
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
        let mut blocks = BlockAllocator::with_spare(0);
        let _low = part(&mut blocks, 30);
        let middle = part(&mut blocks, 40);
        let _high = part(&mut blocks, 30);
        drop(middle);

        let again = part(&mut blocks, 40);
        assert_eq!((*again, again.start()), (0, 30));
    }

    #[test]
    fn a_part_starts_on_a_multiple_of_its_alignment() {
        let mut blocks = BlockAllocator::with_spare(0);
        let _odd = part(&mut blocks, 3);
        let aligned = blocks.allocate(8, 16, |_| true, |_| Err("the first block has room"));
        assert_eq!(aligned.map(|part| part.start()), Ok(16));

        let between = part(&mut blocks, 13);
        assert_eq!(between.start(), 3, "what the alignment skipped is free");
    }

    #[test]
    fn a_block_that_does_not_suit_is_left_alone() {
        let mut blocks = BlockAllocator::with_spare(0);
        let _one = part(&mut blocks, 10);
        let other = blocks.allocate(10, 1, |whole| *whole == 7, |_| Ok::<_, ()>((7, 50)));
        assert_eq!(other.map(|part| *part), Ok(7));
    }

    #[test]
    fn empty_blocks_go_but_for_one_to_spare() {
        let mut blocks = BlockAllocator::with_spare(100);
        let parts = [90, 90, 90].map(|length| part(&mut blocks, length));
        assert_eq!(blocks.block_count(), 3);

        drop(parts);
        blocks.trim();
        assert_eq!(blocks.block_count(), 1);

        let mut strict = BlockAllocator::with_spare(99);
        drop(part(&mut strict, 1));
        strict.trim();
        assert_eq!(strict.block_count(), 0, "the block is longer than spared");
    }

    #[test]
    fn random_parts_never_overlap_and_leave_everything_free() {
        const MIN_BUFFER_BYTES: u64 = 1_000;
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut random = move |below: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % below
        };
        let mut free = FreeRanges::new(MIN_BUFFER_BYTES);
        let mut taken: Vec<Range<u64>> = Vec::new();
        for step in 0..20_000 {
            if random(5) < 3 {
                let (length, align) = (1 + random(60), 1 << random(5));
                if let Some(start) = free.allocate(length, align) {
                    let range = start..start + length;
                    assert!(start.is_multiple_of(align) && range.end <= MIN_BUFFER_BYTES);
                    let apart =
                        |other: &Range<u64>| other.end <= range.start || range.end <= other.start;
                    assert!(taken.iter().all(apart), "step {step}: {range:?} is taken");
                    taken.push(range);
                }
            } else if !taken.is_empty() {
                let at = random(taken.len() as u64) as usize;
                free.free(taken.swap_remove(at));
            }
            let left: u64 = free.0.iter().map(|range| range.end - range.start).sum();
            let held: u64 = taken.iter().map(|range| range.end - range.start).sum();
            assert_eq!(left + held, MIN_BUFFER_BYTES, "step {step}");
            let touching = free.0.windows(2).any(|pair| pair[0].end >= pair[1].start);
            assert!(!touching, "step {step}: free ranges touch");
        }
        taken.drain(..).for_each(|range| free.free(range));
        assert_eq!(
            free.0,
            std::iter::once(0..MIN_BUFFER_BYTES).collect::<Vec<_>>()
        );
    }
}
