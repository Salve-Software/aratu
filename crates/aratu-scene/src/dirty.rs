use std::ops::Range;

/// Slots per dirty page: changing one quad uploads at most one page (1 KiB of rects).
pub const PAGE_SLOTS: usize = 64;

/// Consecutive slots that changed in the same columns.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SlotRun {
    pub slots: Range<usize>,
    pub rects: bool,
    pub styles: bool,
}

/// The pages of a column that changed since the last flush, one bit each.
#[derive(Clone, Debug, Default)]
pub struct DirtyPages {
    words: Vec<u64>,
    any: bool,
}

impl DirtyPages {
    pub(crate) const fn new() -> Self {
        Self {
            words: Vec::new(),
            any: false,
        }
    }

    pub fn is_empty(&self) -> bool {
        !self.any
    }

    /// Returns the bytes allocated.
    pub fn bytes(&self) -> usize {
        self.words.capacity() * size_of::<u64>()
    }

    pub fn mark(&mut self, slot: usize) {
        let page = slot / PAGE_SLOTS;
        let word = page / 64;
        if word >= self.words.len() {
            self.words.resize(word + 1, 0);
        }
        self.words[word] |= 1 << (page % 64);
        self.any = true;
    }

    pub fn mark_all(&mut self, slots: usize) {
        if slots == 0 {
            return;
        }
        let pages = slots.div_ceil(PAGE_SLOTS);
        self.words.clear();
        self.words.resize(pages / 64, u64::MAX);
        if !pages.is_multiple_of(64) {
            self.words.push((1 << (pages % 64)) - 1);
        }
        self.any = true;
    }

    pub fn clear(&mut self) {
        self.words.fill(0);
        self.any = false;
    }

    /// Iterates over the pages marked in either set, in order.
    pub fn union<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = usize> + 'a {
        let words = self.words.len().max(other.words.len());
        let word = |pages: &Self, at: usize| pages.words.get(at).copied().unwrap_or(0);
        (0..words).flat_map(move |at| {
            let mut bits = word(self, at) | word(other, at);
            std::iter::from_fn(move || {
                let bit = (bits != 0).then(|| bits.trailing_zeros() as usize)?;
                bits &= bits - 1;
                Some(at * 64 + bit)
            })
        })
    }

    /// Visits the pages marked in either column, in runs, and clears both.
    pub fn drain_both(
        rects: &mut Self,
        styles: &mut Self,
        slots: usize,
        mut visit: impl FnMut(SlotRun),
    ) {
        let mut emit = |mut run: SlotRun| {
            run.slots.end = run.slots.end.min(slots);
            if !run.slots.is_empty() {
                visit(run);
            }
        };
        let mut run = SlotRun::default();
        for at in 0..rects.words.len().max(styles.words.len()) {
            let word = |pages: &mut Self| pages.words.get_mut(at).map_or(0, std::mem::take);
            let (moved, restyled) = (word(rects), word(styles));
            let mut bits = moved | restyled;
            while bits != 0 {
                let bit = bits.trailing_zeros();
                bits &= bits - 1;
                let start = (at * 64 + bit as usize) * PAGE_SLOTS;
                let (rects, styles) = (moved >> bit & 1 == 1, restyled >> bit & 1 == 1);
                if (run.slots.end, run.rects, run.styles) == (start, rects, styles) {
                    run.slots.end += PAGE_SLOTS;
                } else {
                    let slots = start..start + PAGE_SLOTS;
                    emit(std::mem::replace(
                        &mut run,
                        SlotRun {
                            slots,
                            rects,
                            styles,
                        },
                    ));
                }
            }
        }
        emit(run);
        (rects.any, styles.any) = (false, false);
    }

    pub fn drain(&mut self, slots: usize, mut visit: impl FnMut(Range<usize>)) {
        if !self.any {
            return;
        }
        self.any = false;

        let mut emit = |pages: Range<usize>| {
            let start = pages.start * PAGE_SLOTS;
            let end = (pages.end * PAGE_SLOTS).min(slots);
            if start < end {
                visit(start..end);
            }
        };

        let mut run = None;
        for (index, word) in self.words.iter_mut().enumerate() {
            let bits = std::mem::take(word);
            let base = index * 64;
            match bits {
                0 => {
                    if let Some(start) = run.take() {
                        emit(start..base);
                    }
                }
                u64::MAX => {
                    run.get_or_insert(base);
                }
                _ => {
                    for bit in 0..64 {
                        let set = bits >> bit & 1 == 1;
                        match (set, run) {
                            (true, None) => run = Some(base + bit),
                            (false, Some(start)) => {
                                emit(start..base + bit);
                                run = None;
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        if let Some(start) = run {
            emit(start..self.words.len() * 64);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runs(dirty: &mut DirtyPages, slots: usize) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        dirty.drain(slots, |run| out.push((run.start, run.end)));
        out
    }

    #[test]
    fn one_change_is_one_page() {
        let mut dirty = DirtyPages::default();
        dirty.mark(70);
        assert_eq!(runs(&mut dirty, 100_000), [(64, 128)]);
        assert!(dirty.is_empty());
        assert_eq!(runs(&mut dirty, 100_000), []);
    }

    #[test]
    fn distant_changes_stay_separate() {
        let mut dirty = DirtyPages::default();
        dirty.mark(5);
        dirty.mark(99_000);
        assert_eq!(runs(&mut dirty, 100_000), [(0, 64), (98_944, 99_008)]);
    }

    #[test]
    fn neighbouring_pages_merge_across_word_boundaries() {
        let mut dirty = DirtyPages::default();
        dirty.mark(63 * PAGE_SLOTS);
        dirty.mark(64 * PAGE_SLOTS);
        assert_eq!(
            runs(&mut dirty, 100_000),
            [(63 * PAGE_SLOTS, 65 * PAGE_SLOTS)]
        );
    }

    #[test]
    fn runs_are_clamped_to_the_column() {
        let mut dirty = DirtyPages::default();
        dirty.mark(130);
        assert_eq!(runs(&mut dirty, 131), [(128, 131)]);

        dirty.mark(130);
        assert_eq!(runs(&mut dirty, 100), [], "the column shrank past the page");
    }

    #[test]
    fn pages_marked_twice_are_met_once() {
        let (mut some, mut others) = (DirtyPages::default(), DirtyPages::default());
        for page in [0, 5, 63, 64, 200] {
            some.mark(page * PAGE_SLOTS);
        }
        for page in [5, 6, 64, 1_000] {
            others.mark(page * PAGE_SLOTS + 7);
        }
        let pages: Vec<_> = some.union(&others).collect();
        assert_eq!(pages, [0, 5, 6, 63, 64, 200, 1_000]);
    }

    #[test]
    fn two_columns_are_drained_in_runs_that_changed_alike() {
        let (mut rects, mut styles) = (DirtyPages::default(), DirtyPages::default());
        for page in [0, 1, 2, 63, 64, 65] {
            rects.mark(page * PAGE_SLOTS);
        }
        for page in [2, 3, 64, 65, 200] {
            styles.mark(page * PAGE_SLOTS + 9);
        }
        let mut runs = Vec::new();
        DirtyPages::drain_both(&mut rects, &mut styles, 200 * PAGE_SLOTS + 10, |run| {
            let SlotRun { slots, .. } = run;
            runs.push((slots.start / PAGE_SLOTS, slots.len(), run.rects, run.styles));
        });

        let pages = |count: usize| count * PAGE_SLOTS;
        assert_eq!(
            runs,
            [
                (0, pages(2), true, false),
                (2, pages(1), true, true),
                (3, pages(1), false, true),
                (63, pages(1), true, false),
                (64, pages(2), true, true),
                (200, 10, false, true),
            ]
        );
        assert!(rects.is_empty() && styles.is_empty());
        DirtyPages::drain_both(&mut rects, &mut styles, 100_000, |run| panic!("{run:?}"));
    }

    #[test]
    fn mark_all_covers_the_whole_column() {
        for slots in [1, 63, 64, 65, 4_096, 4_097, 100_000] {
            let mut dirty = DirtyPages::default();
            dirty.mark_all(slots);
            assert_eq!(runs(&mut dirty, slots), [(0, slots)], "slots = {slots}");
        }

        let mut dirty = DirtyPages::default();
        dirty.mark_all(0);
        assert!(dirty.is_empty());
    }
}
