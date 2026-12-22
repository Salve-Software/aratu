//! How each box is drawn: by the simplest shader that can, and without what a later box hides of
//! it, unless changing to that costs more.

use std::ops::Range;

use aratu_scene::{PAGE_SLOTS, Placement, QuadStyle, Rect, Rgba, Store};

use crate::Viewport;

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
/// What the sixteen corners of a box with a part left out cost, in the same pixels.
const CORNERS: f32 = 1_000.0;
/// How many slots after a box the ones that may hide part of it are looked for.
const AHEAD: usize = 8;
/// The ways to draw a box: with each look, and with the last two without what another hides.
const WAYS: [(Look, bool); 5] = [
    (Look::Plain, false),
    (Look::Rich, false),
    (Look::Whole, false),
    (Look::Rich, true),
    (Look::Whole, true),
];

/// How far from whole pixels a box may be and still go over the whole viewport.
const SLACK: f32 = 0.01;

/// The runs of slots each look draws in a layer, kept up with the pages that change.
#[derive(Default)]
pub struct Looks {
    pages: Vec<Page>,
    covers: Vec<(u32, Rect, Rgba)>,
    slots: usize,
}

impl Looks {
    /// Takes in the pages that changed, before they are flushed.
    pub fn sync(&mut self, boxes: &Store<QuadStyle>, viewport: Viewport) {
        self.resize(boxes.slots());
        let pages = self.pages.len();
        for page in boxes.dirty_pages().take_while(|at| *at < pages) {
            let first = page * PAGE_SLOTS;
            let slots = first..self.slots.min(first + PAGE_SLOTS);
            let (rects, styles) = (&boxes.rects()[slots.clone()], &boxes.styles()[slots]);
            self.take(first, rects, styles, viewport);
        }
    }

    /// Makes room for so many slots, with nothing yet in the ones there were not.
    pub fn resize(&mut self, slots: usize) {
        self.slots = slots;
        self.pages.resize(slots.div_ceil(PAGE_SLOTS), Page::EMPTY);
        self.covers.retain(|(slot, ..)| (*slot as usize) < slots);
    }

    /// Takes in whole pages as they are now, from the first slot of one of them on.
    pub fn take(&mut self, first: usize, rects: &[Rect], styles: &[QuadStyle], viewport: Viewport) {
        let pages = rects.chunks(PAGE_SLOTS).zip(styles.chunks(PAGE_SLOTS));
        for (page, (rects, styles)) in (first / PAGE_SLOTS..).zip(pages) {
            let sketch = Sketch::new(rects, styles);
            self.pages[page] = Page::new(&sketch, rects, styles, viewport);
            self.cover(page, &sketch, rects, styles, viewport);
        }
    }

    /// Notes the boxes of a page that can hide everything before them.
    fn cover(
        &mut self,
        page: usize,
        sketch: &Sketch,
        rects: &[Rect],
        styles: &[QuadStyle],
        viewport: Viewport,
    ) {
        (self.covers).retain(|(slot, ..)| *slot as usize / PAGE_SLOTS != page);
        let slack = SLACK / viewport.scale;
        let [width, height] = viewport.points().map(|side| side - slack);
        if sketch.widest < width || sketch.tallest < height {
            return;
        }
        for (slot, (rect, style)) in rects.iter().zip(styles).enumerate() {
            let is_large = rect.w >= width && rect.h >= height;
            if is_large && style.is_opaque() {
                let slot = (page * PAGE_SLOTS + slot) as u32;
                self.covers.push((slot, *rect, style.fill));
            }
        }
    }

    /// The last box that goes over the whole viewport from a place, and the color it paints it.
    fn backdrop(&self, viewport: Viewport, place: &Placement) -> Option<(u32, Rgba)> {
        let whole = [0, 0, viewport.width, viewport.height];
        let clip = place
            .clip
            .map_or(Some(whole), |clip| viewport.scissor(clip));
        if clip != Some(whole) || !is_solid(place) {
            return None;
        }
        let ([width, height], slack) = (viewport.points(), SLACK / viewport.scale);
        let is_whole = |rect: &Rect| {
            let [x, y] = [rect.x + place.offset[0], rect.y + place.offset[1]];
            let [w, h] = [rect.w + place.stretch[0], rect.h + place.stretch[1]];
            let Rect { x, y, w, h } = place.transform.bounds(Rect { x, y, w, h });
            let starts = x <= slack && y <= slack;
            starts && x + w >= width - slack && y + h >= height - slack
        };
        let covers = self.covers.iter().filter(|(_, rect, _)| is_whole(rect));
        let last = covers.max_by_key(|(slot, ..)| *slot)?;
        Some((last.0, last.2))
    }

    /// Goes over the runs from a slot on, in order, but for the pages with nothing in `sight`: the
    /// look, how far ahead of each box is one that may hide part of it, or zero, and the slots.
    pub fn runs(
        &self,
        from: u32,
        sight: Rect,
        place: &Placement,
        mut draw: impl FnMut(Look, u32, Range<u32>),
    ) {
        let hides = is_solid(place);
        let [wider, taller] = place.stretch.map(|by| by.max(0.0));
        let sight = Rect {
            x: sight.x - wider,
            y: sight.y - taller,
            w: sight.w + wider,
            h: sight.h + taller,
        };
        let (mut last, mut run) = ((Look::Plain, 0), 0..0);
        let from = from as usize;
        for (at, page) in self.pages.iter().enumerate().skip(from / PAGE_SLOTS) {
            if !page.is_in(sight) {
                continue;
            }
            let first = at * PAGE_SLOTS;
            let count = PAGE_SLOTS.min(self.slots - first);
            let ahead = usize::from(page.ahead);
            let reaches = self.slots.saturating_sub(first + ahead);
            let mut slot = from.saturating_sub(first);
            while slot < count {
                let (look, is_cut, length) = page.run(slot);
                let is_cut = is_cut && hides && slot < reaches;
                let most = if is_cut { count.min(reaches) } else { count };
                let end = (slot + length).min(most);
                let slots = (first + slot) as u32..(first + end) as u32;
                let way = (look, if is_cut { ahead as u32 } else { 0 });
                if (way, slots.start) == (last, run.end) {
                    run.end = slots.end;
                } else {
                    let before = std::mem::replace(&mut run, slots);
                    let (look, ahead) = std::mem::replace(&mut last, way);
                    if !before.is_empty() {
                        draw(look, ahead, before);
                    }
                }
                slot = end;
            }
        }
        if !run.is_empty() {
            draw(last.0, last.1, run);
        }
    }
}

/// Whether what a box hides of another is the same from this place: whole, and not turned.
fn is_solid(place: &Placement) -> bool {
    let [_, b, c, _] = place.transform.matrix;
    place.opacity >= 1.0 && [b, c] == [0.0; 2]
}

/// Where a frame starts: after the last box that hides all before it, and cleared to its color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    pub layer: usize,
    slot: u32,
    pub clear: Rgba,
}

impl Start {
    /// Goes over the layers from the last one painted; with no such box all of them are drawn.
    pub fn find<'a, L>(viewport: Viewport, clear: Rgba, layers: L) -> Self
    where
        L: DoubleEndedIterator<Item = (&'a Looks, &'a Placement)> + ExactSizeIterator,
    {
        let mut layers = layers.enumerate().rev();
        let found = layers.find_map(|(layer, (looks, place))| {
            let (slot, clear) = looks.backdrop(viewport, place)?;
            let slot = slot + 1;
            Some(Self { layer, slot, clear })
        });
        let (layer, slot) = (0, 0);
        found.unwrap_or(Self { layer, slot, clear })
    }

    /// The first slot of a layer to draw.
    pub fn slot(&self, layer: usize) -> u32 {
        if layer == self.layer { self.slot } else { 0 }
    }
}

/// The slots of a page that the second and the third look draw, the ones without what the box so
/// many slots ahead hides, and what all of them cover.
#[derive(Clone, Copy)]
struct Page {
    rich: u64,
    whole: u64,
    cut: u64,
    ahead: u8,
    low: [f32; 2],
    high: [f32; 2],
}

/// What has to be drawn of a slot: the look it takes at least, its pixels, how many of them
/// another box hides, and whether that one would be in the next page.
#[derive(Clone, Copy, Default)]
struct Need {
    look: Look,
    pixels: f32,
    hidden: f32,
    is_beyond: bool,
}

impl Need {
    fn cost(&self, way: usize) -> f32 {
        let (look, is_cut) = WAYS[way];
        if look < self.look {
            return f32::INFINITY;
        }
        match is_cut && self.pixels > 0.0 {
            false => self.pixels * PIXEL[look as usize],
            true if self.is_beyond => self.pixels * PIXEL[self.look as usize],
            true => (self.pixels - self.hidden) * PIXEL[look as usize] + CORNERS,
        }
    }
}

impl Page {
    const EMPTY: Self = Self {
        rich: 0,
        whole: 0,
        cut: 0,
        ahead: 0,
        low: [f32::INFINITY; 2],
        high: [f32::NEG_INFINITY; 2],
    };

    fn new(sketch: &Sketch, rects: &[Rect], styles: &[QuadStyle], viewport: Viewport) -> Self {
        let density = viewport.scale * viewport.scale;
        let page = Self {
            low: sketch.low,
            high: sketch.high,
            ..Self::EMPTY
        };
        let is_simple = !sketch.has_others && sketch.largest * density <= CHANGE;
        match is_simple {
            true => page,
            false => page.divided(rects, styles, density),
        }
    }

    /// The page with a look for each of its boxes, of which some are large or more than a fill.
    fn divided(mut self, rects: &[Rect], styles: &[QuadStyle], density: f32) -> Self {
        let mut boxes = [Need::default(); PAGE_SLOTS];
        let (mut most, mut least, mut largest) = (Look::Plain, Look::Whole, 0.0_f32);
        for (slot, (rect, style)) in rects.iter().zip(styles).enumerate() {
            if rect.w.max(rect.h) <= 0.0 || style.is_transparent() {
                continue;
            }
            let [low, high] = painted(rect, style);
            let look = Look::of(style);
            for side in 0..2 {
                self.low[side] = self.low[side].min(low[side]);
                self.high[side] = self.high[side].max(high[side]);
            }
            let pixels = (high[0] - low[0]) * (high[1] - low[1]) * density;
            boxes[slot] = Need {
                look,
                pixels,
                ..Need::default()
            };
            (most, least) = (most.max(look), least.min(look));
            largest = largest.max(pixels);
        }
        if largest > CHANGE {
            self.ahead = hide(rects, styles, density, &mut boxes);
        }
        if most == least && self.ahead == 0 {
            match most {
                Look::Plain => {}
                Look::Rich => self.rich = u64::MAX,
                Look::Whole => self.whole = u64::MAX,
            }
        } else if most > Look::Plain || self.ahead > 0 {
            let ways = if self.ahead > 0 { WAYS.len() } else { 3 };
            for (slot, way) in cheapest(&boxes, ways).into_iter().enumerate() {
                let (look, is_cut) = WAYS[way];
                self.rich |= u64::from(look == Look::Rich) << slot;
                self.whole |= u64::from(look == Look::Whole) << slot;
                self.cut |= u64::from(is_cut) << slot;
            }
        }
        self
    }

    /// The look of a slot, whether part of it may be left out, and how many from it on are alike.
    fn run(&self, slot: usize) -> (Look, bool, usize) {
        let masks = [self.rich, self.whole, self.cut].map(|mask| mask >> slot);
        let [is_rich, is_whole, is_cut] = masks.map(|mask| mask & 1 == 1);
        let alike = masks.map(|mask| if mask & 1 == 1 { mask } else { !mask });
        let look = match (is_rich, is_whole) {
            (true, _) => Look::Rich,
            (_, true) => Look::Whole,
            _ => Look::Plain,
        };
        let length = (alike[0] & alike[1] & alike[2]).trailing_ones();
        (look, is_cut, length as usize)
    }

    fn is_in(&self, sight: Rect) -> bool {
        self.low[0] < sight.x + sight.w
            && self.high[0] > sight.x
            && self.low[1] < sight.y + sight.h
            && self.high[1] > sight.y
    }
}

/// A page at a glance: what its boxes cover, but for the blur of shadows, how large they get, and
/// whether some have more than a fill.
struct Sketch {
    low: [f32; 2],
    high: [f32; 2],
    widest: f32,
    tallest: f32,
    largest: f32,
    has_others: bool,
}

impl Sketch {
    /// Has no branches, to be done for several slots at once.
    fn new(rects: &[Rect], styles: &[QuadStyle]) -> Self {
        let mut ends = [f32::INFINITY; 4];
        let (mut sizes, mut has_others) = ([0.0_f32; 4], false);
        for (Rect { x, y, w, h }, style) in rects.iter().zip(styles) {
            let is_seen = ((*w > 0.0) | (*h > 0.0)) & !style.is_transparent();
            let own = [*x, *y, -(x + w), -(y + h)];
            for (end, own) in ends.iter_mut().zip(own) {
                *end = end.min(if is_seen { own } else { f32::INFINITY });
            }
            for (size, own) in sizes.iter_mut().zip([*w, *h, w * h, 0.0]) {
                *size = size.max(if is_seen { own } else { 0.0 });
            }
            has_others |= is_seen & !style.is_plain();
        }
        let [low_x, low_y, high_x, high_y] = ends;
        let [widest, tallest, largest, _] = sizes;
        Self {
            low: [low_x, low_y],
            high: [-high_x, -high_y],
            widest,
            tallest,
            largest,
            has_others,
        }
    }
}

/// The ends of what a box paints, the blur of a shadow included.
fn painted(rect: &Rect, style: &QuadStyle) -> [[f32; 2]; 2] {
    let reach = style.shadow_margin();
    let low = [rect.x - reach, rect.y - reach];
    [low, [rect.x + rect.w + reach, rect.y + rect.h + reach]]
}

/// How far ahead are the boxes that hide the most of others, or zero, noting what they hide.
fn hide(rects: &[Rect], styles: &[QuadStyle], density: f32, boxes: &mut [Need; PAGE_SLOTS]) -> u8 {
    let mut parts = [None; PAGE_SLOTS];
    for (part, (rect, style)) in parts.iter_mut().zip(rects.iter().zip(styles)) {
        *part = style.opaque_rect(*rect);
    }
    let hidden = |slot: usize, by: usize| {
        let Some(Rect { x, y, w, h }) = parts.get(by).copied().flatten() else {
            return 0.0;
        };
        let [low, high] = painted(&rects[slot], &styles[slot]);
        let across = high[0].min(x + w) - low[0].max(x);
        let down = high[1].min(y + h) - low[1].max(y);
        across.max(0.0) * down.max(0.0) * density
    };
    let mut saved = [0.0_f32; AHEAD + 1];
    for (slot, need) in boxes.iter().enumerate() {
        if need.pixels > CHANGE {
            for (ahead, saved) in saved.iter_mut().enumerate().skip(1) {
                *saved += hidden(slot, slot + ahead) * PIXEL[need.look as usize];
            }
        }
    }
    let mut ahead = 0;
    for (at, by) in saved.iter().enumerate() {
        if *by > saved[ahead].max(CHANGE) {
            ahead = at;
        }
    }
    if ahead > 0 {
        for (slot, need) in boxes.iter_mut().enumerate().take(rects.len()) {
            need.is_beyond = slot + ahead >= PAGE_SLOTS;
            if need.pixels > 0.0 {
                need.hidden = hidden(slot, slot + ahead);
            }
        }
    }
    ahead as u8
}

/// The ways of the first so many that cost the least for boxes one after the other.
fn cheapest(boxes: &[Need; PAGE_SLOTS], ways: usize) -> [usize; PAGE_SLOTS] {
    let least = |costs: &[f32]| {
        let mut least = 0;
        for way in 1..costs.len() {
            if costs[way] < costs[least] {
                least = way;
            }
        }
        least
    };
    let mut costs = [0.0; WAYS.len()];
    let mut before = [[0; WAYS.len()]; PAGE_SLOTS];
    for (from, need) in before.iter_mut().zip(boxes) {
        let other = least(&costs[..ways]);
        let changed = costs[other] + CHANGE;
        for (way, cost) in costs[..ways].iter_mut().enumerate() {
            from[way] = if *cost <= changed { way } else { other };
            *cost = cost.min(changed) + need.cost(way);
        }
    }
    let mut way = least(&costs[..ways]);
    let mut drawn = [0; PAGE_SLOTS];
    for (drawn, from) in drawn.iter_mut().zip(&before).rev() {
        *drawn = way;
        way = from[way];
    }
    drawn
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cost(boxes: &[Need], ways: &[usize]) -> f32 {
        let pixels = (boxes.iter().zip(ways)).map(|(need, way)| need.cost(*way));
        let changes = ways.windows(2).filter(|pair| pair[0] != pair[1]).count();
        pixels.sum::<f32>() + changes as f32 * CHANGE
    }

    #[test]
    fn no_other_ways_cost_less() {
        const BOXES: usize = 6;
        let mut seed: u32 = 1;
        let mut below = |end: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % end
        };
        for round in 0..300 {
            let ways = [3, WAYS.len()][round % 2];
            let mut boxes = [Need::default(); PAGE_SLOTS];
            for need in &mut boxes[..BOXES] {
                let pixels = below(40_000) as f32;
                *need = Need {
                    look: Look::ALL[below(3) as usize],
                    pixels,
                    hidden: pixels * below(3) as f32 / 2.0,
                    is_beyond: below(5) == 0,
                };
            }
            let taken = &boxes[..BOXES];
            let least = (0..ways.pow(BOXES as u32))
                .map(|mut choice| {
                    let each = [(); BOXES].map(|()| {
                        let way = choice % ways;
                        choice /= ways;
                        way
                    });
                    cost(taken, &each)
                })
                .fold(f32::INFINITY, f32::min);
            let found = cost(taken, &cheapest(&boxes, ways)[..BOXES]);
            assert!(
                (found - least).abs() < 1.0,
                "round {round}: {found}, {least}"
            );
        }
    }
}
