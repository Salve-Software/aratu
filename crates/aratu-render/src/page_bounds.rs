//! Where the items of a layer are, page by page: one look tells that all of a page is out of sight.

use std::ops::Range;

use aratu_scene::{PAGE_SLOTS, Rect};
use bytemuck::Pod;

use crate::StoreChange;

// The near sides, and the far ones with the other sign: a processor finds the least of four at once.
#[derive(Clone, Copy)]
pub(crate) struct Bounds([f32; 4]);

impl Bounds {
    pub(crate) const NOTHING: Self = Self([f32::INFINITY; 4]);

    pub(crate) fn add(&mut self, Rect { x, y, w, h }: Rect, is_painted: bool) {
        for (end, own) in self.0.iter_mut().zip([x, y, -(x + w), -(y + h)]) {
            *end = end.min(if is_painted { own } else { f32::INFINITY });
        }
    }

    pub(crate) fn is_in(&self, sight: Rect) -> bool {
        let [left, top, right, bottom] = self.0;
        left < sight.x + sight.w && -right > sight.x && top < sight.y + sight.h && -bottom > sight.y
    }

    pub(crate) fn rect(&self) -> Option<Rect> {
        let [left, top, right, bottom] = self.0;
        (left < f32::INFINITY).then(|| Rect::new(left, top, -right - left, -bottom - top))
    }

    pub(crate) fn of_all<'a>(pages: impl Iterator<Item = &'a Self>) -> Option<Rect> {
        let mut all = Self::NOTHING;
        for page in pages {
            for (end, own) in all.0.iter_mut().zip(page.0) {
                *end = end.min(own);
            }
        }
        all.rect()
    }
}

/// The bounds of each page of pictures or letters.
#[derive(Clone, Default)]
pub struct PageBounds {
    pages: Vec<Bounds>,
    slots: usize,
}

impl PageBounds {
    /// Takes a change of the items, which are at `rects` now.
    pub fn follow<S: Pod>(&mut self, change: &StoreChange<'_, S>, rects: &[Rect]) {
        self.slots = rects.len();
        self.pages
            .resize(rects.len().div_ceil(PAGE_SLOTS), Bounds::NOTHING);
        for update in change.runs().filter(|update| update.run.rects) {
            let slots = update.run.slots.clone();
            let pages = &mut self.pages[slots.start / PAGE_SLOTS..];
            for (page, rects) in pages.iter_mut().zip(rects[slots].chunks(PAGE_SLOTS)) {
                *page = Bounds::NOTHING;
                for rect in rects {
                    page.add(*rect, rect.w > 0.0 && rect.h > 0.0);
                }
            }
        }
    }

    pub fn slots(&self) -> usize {
        self.slots
    }

    /// Returns the bounds of all items, or `None` when there are none to see.
    pub fn all(&self) -> Option<Rect> {
        Bounds::of_all(self.pages.iter())
    }

    /// Iterates over the pages with an item in `sight`, or near it: their slots and their bounds.
    pub fn in_sight(&self, sight: Rect) -> impl Iterator<Item = (Range<usize>, Rect)> {
        in_sight(self.pages.iter(), self.slots, sight)
    }
}

pub(crate) fn in_sight<'a>(
    pages: impl Iterator<Item = &'a Bounds>,
    slots: usize,
    sight: Rect,
) -> impl Iterator<Item = (Range<usize>, Rect)> {
    let pages = pages.enumerate().filter(move |(_, page)| page.is_in(sight));
    pages.filter_map(move |(at, page)| {
        let first = at * PAGE_SLOTS;
        Some((first..slots.min(first + PAGE_SLOTS), page.rect()?))
    })
}
