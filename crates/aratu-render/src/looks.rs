//! Which shader draws each box: the simplest that can, unless changing to it costs more.

use std::ops::Range;

use aratu_scene::{PAGE_SLOTS, QuadStyle, Rect, Store};

/// A shader of boxes, which draws all that the ones before it do: fills with corners all alike,
/// then borders, gradients and corners that differ, and then shadows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Look {
    #[default]
    Plain,
    Rich,
    Whole,
}

impl Look {
    pub const ALL: [Self; 3] = [Self::Plain, Self::Rich, Self::Whole];

    /// The simplest one that draws a style.
    fn of(style: &QuadStyle) -> Self {
        match style {
            style if style.is_plain() => Self::Plain,
            style if style.is_shadow() => Self::Whole,
            _ => Self::Rich,
        }
    }
}

/// What a pixel costs each look: 1, 1.3 and 4.7 on SwiftShader, and 1, 1.9 and 1.6 on an M4.
const PIXEL: [f32; 3] = [1.0, 1.5, 4.0];
/// What a change costs, in pixels of the first look: 13,000 on SwiftShader, 21,000 on an M4.
const CHANGE: f32 = 16_000.0;

/// The runs of slots each look draws in a layer, kept up with the pages that change.
#[derive(Default)]
pub struct Looks {
    pages: Vec<Page>,
    slots: usize,
}

impl Looks {
    /// Takes in the pages that changed, before they are flushed, for so many pixels a point.
    pub fn sync(&mut self, boxes: &Store<QuadStyle>, scale: f32) {
        self.slots = boxes.slots();
        let pages = self.slots.div_ceil(PAGE_SLOTS);
        self.pages.resize(pages, Page::EMPTY);
        for at in boxes.dirty_pages().take_while(|at| *at < pages) {
            let slots = at * PAGE_SLOTS..self.slots.min((at + 1) * PAGE_SLOTS);
            let (rects, styles) = (&boxes.rects()[slots.clone()], &boxes.styles()[slots]);
            self.pages[at] = Page::new(rects, styles, scale * scale);
        }
    }

    /// Goes over the runs in slot order, but for the pages with nothing inside `sight`.
    pub fn runs(&self, sight: Rect, mut draw: impl FnMut(Look, Range<u32>)) {
        let (mut last, mut run) = (Look::Plain, 0..0);
        for (at, page) in self.pages.iter().enumerate() {
            if !page.is_in(sight) {
                continue;
            }
            let first = at * PAGE_SLOTS;
            let count = PAGE_SLOTS.min(self.slots - first);
            let mut slot = 0;
            while slot < count {
                let (look, length) = page.run(slot);
                let end = (slot + length).min(count);
                let slots = (first + slot) as u32..(first + end) as u32;
                if (look, slots.start) == (last, run.end) {
                    run.end = slots.end;
                } else {
                    let before = std::mem::replace(&mut run, slots);
                    let look = std::mem::replace(&mut last, look);
                    if !before.is_empty() {
                        draw(look, before);
                    }
                }
                slot = end;
            }
        }
        if !run.is_empty() {
            draw(last, run);
        }
    }
}

/// The slots of a page that the second and the third look draw, and what all of them cover.
#[derive(Clone, Copy)]
struct Page {
    rich: u64,
    whole: u64,
    low: [f32; 2],
    high: [f32; 2],
}

impl Page {
    const EMPTY: Self = Self {
        rich: 0,
        whole: 0,
        low: [f32::INFINITY; 2],
        high: [f32::NEG_INFINITY; 2],
    };

    fn new(rects: &[Rect], styles: &[QuadStyle], density: f32) -> Self {
        let mut page = Self::EMPTY;
        let mut boxes = [(Look::Plain, 0.0); PAGE_SLOTS];
        let mut most = Look::Plain;
        for (slot, (rect, style)) in rects.iter().zip(styles).enumerate() {
            if rect.w <= 0.0 || rect.h <= 0.0 || style.is_clear() {
                continue;
            }
            let reach = style.reach();
            let low = [rect.x - reach, rect.y - reach];
            let high = [rect.x + rect.w + reach, rect.y + rect.h + reach];
            let look = Look::of(style);
            for side in 0..2 {
                page.low[side] = page.low[side].min(low[side]);
                page.high[side] = page.high[side].max(high[side]);
            }
            let area = (high[0] - low[0]) * (high[1] - low[1]);
            boxes[slot] = (look, area * density);
            most = most.max(look);
        }
        if most > Look::Plain {
            for (slot, look) in cheapest(&boxes).into_iter().enumerate() {
                page.rich |= u64::from(look == Look::Rich) << slot;
                page.whole |= u64::from(look == Look::Whole) << slot;
            }
        }
        page
    }

    /// The look of a slot, and how many from it on have the same.
    fn run(&self, slot: usize) -> (Look, usize) {
        let plain = !(self.rich | self.whole);
        let mut looks = Look::ALL
            .into_iter()
            .zip([plain, self.rich, self.whole].map(|slots| (slots >> slot).trailing_ones()));
        let found = looks.find(|(_, length)| *length > 0);
        found.map_or((Look::Plain, PAGE_SLOTS), |(look, length)| {
            (look, length as usize)
        })
    }

    fn is_in(&self, sight: Rect) -> bool {
        self.low[0] < sight.x + sight.w
            && self.high[0] > sight.x
            && self.low[1] < sight.y + sight.h
            && self.high[1] > sight.y
    }
}

/// The looks that cost the least for boxes that each take some look at least, and their pixels.
fn cheapest(boxes: &[(Look, f32); PAGE_SLOTS]) -> [Look; PAGE_SLOTS] {
    let least = |costs: &[f32; 3]| {
        let mut least = 0;
        for look in 1..costs.len() {
            if costs[look] < costs[least] {
                least = look;
            }
        }
        least
    };
    let mut costs = [0.0; 3];
    let mut before = [[0; 3]; PAGE_SLOTS];
    for (from, (needed, pixels)) in before.iter_mut().zip(boxes) {
        let other = least(&costs);
        let changed = costs[other] + CHANGE;
        for (look, cost) in costs.iter_mut().enumerate() {
            from[look] = if *cost <= changed { look } else { other };
            *cost = match look < *needed as usize {
                true => f32::INFINITY,
                false => cost.min(changed) + pixels * PIXEL[look],
            };
        }
    }
    let mut look = least(&costs);
    let mut looks = [Look::Plain; PAGE_SLOTS];
    for (drawn, from) in looks.iter_mut().zip(&before).rev() {
        *drawn = Look::ALL[look];
        look = from[look];
    }
    looks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cost(boxes: &[(Look, f32)], looks: &[usize]) -> f32 {
        let pixels = (boxes.iter().zip(looks)).map(|((_, pixels), look)| pixels * PIXEL[*look]);
        let changes = looks.windows(2).filter(|pair| pair[0] != pair[1]).count();
        pixels.sum::<f32>() + changes as f32 * CHANGE
    }

    #[test]
    fn no_other_looks_cost_less() {
        const BOXES: usize = 7;
        let mut seed: u32 = 1;
        let mut below = |end: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % end
        };
        for round in 0..300 {
            let mut boxes = [(Look::Plain, 0.0); PAGE_SLOTS];
            for taken in &mut boxes[..BOXES] {
                *taken = (Look::ALL[below(3) as usize], below(40_000) as f32);
            }
            let boxes_taken = &boxes[..BOXES];
            let least = (0..3_usize.pow(BOXES as u32))
                .map(|mut choice| {
                    [(); BOXES].map(|()| {
                        let look = choice % 3;
                        choice /= 3;
                        look
                    })
                })
                .filter(|looks| {
                    let mut each = looks.iter().zip(boxes_taken);
                    each.all(|(look, (needed, _))| *look >= *needed as usize)
                })
                .map(|looks| cost(boxes_taken, &looks))
                .fold(f32::INFINITY, f32::min);
            let found = cheapest(&boxes).map(|look| look as usize);
            let found = cost(boxes_taken, &found[..BOXES]);
            assert!(
                (found - least).abs() < 1.0,
                "round {round}: {found}, {least}"
            );
        }
    }
}
