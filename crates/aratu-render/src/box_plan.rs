//! Chooses the shader of each box and skips the pixels that later boxes hide.

use std::ops::Range;

use aratu_scene::{PAGE_SLOTS, Placement, QuadKind, QuadStyle, Rect, Rgba, Store};

use crate::Viewport;

/// The shaders for boxes. Each one can also draw what the previous ones do, but for `Ramp`, which
/// samples the image of the gradients, or one that a box shows, and draws nothing else.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum BoxShader {
    #[default]
    Plain,
    Rich,
    Whole,
    Ramp,
}

impl BoxShader {
    pub const ALL: [Self; 4] = [Self::Plain, Self::Rich, Self::Whole, Self::Ramp];

    fn draws(self, other: Self) -> bool {
        self == other || (self != Self::Ramp && other < self)
    }

    fn for_box(rect: &Rect, style: &QuadStyle) -> Self {
        if style.is_plain() {
            Self::Plain
        } else if style.samples_an_image() {
            Self::Ramp
        } else if style.is_shadow() || style.has_long_arc([rect.w, rect.h]) {
            Self::Whole
        } else {
            Self::Rich
        }
    }
}

// Relative cost per pixel: 1, 1.3 and 4.7 on SwiftShader; 1, 1.9 and 1.6 on an Apple M4.
const PIXEL_COST: [f32; 4] = [1.0, 1.5, 4.0, 2.0];
// Cost of a pipeline change in pixels of the first shader: 13,000 on SwiftShader, 21,000 on an M4.
const SWITCH_COST: f32 = 16_000.0;
const SPLIT_COST: f32 = 1_000.0;
const MAX_LOOKAHEAD: usize = 8;
const VARIANTS: [(BoxShader, bool); 6] = [
    (BoxShader::Plain, false),
    (BoxShader::Rich, false),
    (BoxShader::Whole, false),
    (BoxShader::Ramp, false),
    (BoxShader::Rich, true),
    (BoxShader::Whole, true),
];
const UNCUT_VARIANTS: usize = 4;

const EDGE_TOLERANCE: f32 = 0.01;

/// The runs of slots that each shader draws in a layer, updated with the pages that change.
#[derive(Clone, Default)]
pub struct BoxPlan {
    pages: Vec<PagePlan>,
    covers: Vec<(u32, Rect, Rgba)>,
    images: Vec<(u32, u32)>,
    slots: usize,
}

impl BoxPlan {
    /// Updates the pages that changed; must run before they are flushed.
    pub fn sync(&mut self, boxes: &Store<QuadStyle>, viewport: Viewport) {
        self.resize(boxes.slots());
        let pages = self.pages.len();
        for page in boxes.dirty_pages().take_while(|at| *at < pages) {
            let first = page * PAGE_SLOTS;
            let slots = first..self.slots.min(first + PAGE_SLOTS);
            let (rects, styles) = (&boxes.rects()[slots.clone()], &boxes.styles()[slots]);
            self.update_pages(first, rects, styles, viewport);
        }
    }

    pub fn slots(&self) -> usize {
        self.slots
    }

    /// Sets the number of slots.
    pub fn resize(&mut self, slots: usize) {
        self.slots = slots;
        self.pages
            .resize(slots.div_ceil(PAGE_SLOTS), PagePlan::EMPTY);
        self.covers.retain(|(slot, ..)| (*slot as usize) < slots);
        self.images.retain(|(slot, _)| (*slot as usize) < slots);
    }

    /// Updates whole pages with their current content, starting at slot `first`.
    pub fn update_pages(
        &mut self,
        first: usize,
        rects: &[Rect],
        styles: &[QuadStyle],
        viewport: Viewport,
    ) {
        let pages = rects.chunks(PAGE_SLOTS).zip(styles.chunks(PAGE_SLOTS));
        for (page, (rects, styles)) in (first / PAGE_SLOTS..).zip(pages) {
            let sketch = PageSummary::new(rects, styles);
            self.pages[page] = PagePlan::new(&sketch, rects, styles, viewport);
            self.find_backdrops(page, &sketch, rects, styles, viewport);
            if sketch.has_others || !self.images.is_empty() {
                self.find_images(page, styles);
            }
        }
    }

    fn find_images(&mut self, page: usize, styles: &[QuadStyle]) {
        let first = (page * PAGE_SLOTS) as u32;
        let from = self.images.partition_point(|(slot, _)| *slot < first);
        let to = self
            .images
            .partition_point(|(slot, _)| *slot < first + PAGE_SLOTS as u32);
        let images = (first..)
            .zip(styles)
            .filter_map(|(slot, style)| match style.kind() {
                QuadKind::Image { slot: image } => Some((slot, image.into())),
                _ => None,
            });
        self.images.splice(from..to, images);
    }

    /// Takes a run of `BoxShader::Ramp` apart: into the slots that show an image, each with that
    /// one, and into runs of gradients between them.
    pub fn sampled(&self, slots: Range<u32>) -> impl Iterator<Item = (Option<u32>, Range<u32>)> {
        let first = self.images.partition_point(|(slot, _)| *slot < slots.start);
        let mut images = self.images[first..]
            .iter()
            .take_while(move |(slot, _)| *slot < slots.end);
        let (mut from, mut next) = (slots.start, images.next());
        std::iter::from_fn(move || {
            let (image, end) = match next {
                Some((slot, image)) if *slot == from => {
                    next = images.next();
                    (Some(*image), from + 1)
                }
                Some((slot, _)) => (None, *slot),
                None => (None, slots.end),
            };
            let run = from..end;
            from = end;
            (!run.is_empty()).then_some((image, run))
        })
    }

    fn find_backdrops(
        &mut self,
        page: usize,
        sketch: &PageSummary,
        rects: &[Rect],
        styles: &[QuadStyle],
        viewport: Viewport,
    ) {
        (self.covers).retain(|(slot, ..)| *slot as usize / PAGE_SLOTS != page);
        let slack = EDGE_TOLERANCE / viewport.scale;
        let [width, height] = viewport.logical_size().map(|side| side - slack);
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

    fn backdrop(&self, viewport: Viewport, place: &Placement) -> Option<(u32, Rgba)> {
        let whole = [0, 0, viewport.width, viewport.height];
        let is_cut = place
            .clip
            .is_some_and(|clip| viewport.scissor(clip.rect) != Some(whole));
        if is_cut || !keeps_occlusion(place) {
            return None;
        }
        let ([width, height], slack) = (viewport.logical_size(), EDGE_TOLERANCE / viewport.scale);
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

    /// Visits the runs from slot `from` on that are in `sight`, with their shader and the distance
    /// to the box that hides part of each one.
    pub fn runs(
        &self,
        from: u32,
        sight: Rect,
        place: &Placement,
        mut draw: impl FnMut(BoxShader, u32, Range<u32>),
    ) {
        let hides = keeps_occlusion(place);
        let is_cut_round = place.has_round_clip();
        let gets_smaller = place.stretch.iter().any(|by| *by < 0.0);
        let [wider, taller] = place.stretch.map(|by| by.max(0.0));
        let sight = Rect {
            x: sight.x - wider,
            y: sight.y - taller,
            w: sight.w + wider,
            h: sight.h + taller,
        };
        let (mut last, mut run) = ((BoxShader::Plain, 0), 0..0);
        let from = from as usize;
        for (at, page) in self.pages.iter().enumerate().skip(from / PAGE_SLOTS) {
            if !page.is_in(sight) {
                continue;
            }
            let first = at * PAGE_SLOTS;
            let count = PAGE_SLOTS.min(self.slots - first);
            let may_have_long_arcs = gets_smaller && page.has_uneven_corners;
            let ahead = usize::from(page.ahead);
            let reaches = self.slots.saturating_sub(first + ahead);
            let mut slot = from.saturating_sub(first);
            while slot < count {
                let (shader, is_cut, length) = page.run_at(slot);
                let is_cut = is_cut && hides && slot < reaches;
                let most = if is_cut { count.min(reaches) } else { count };
                let end = (slot + length).min(most);
                let slots = (first + slot) as u32..(first + end) as u32;
                let needs_all = is_cut_round || may_have_long_arcs;
                let way = if needs_all && shader != BoxShader::Ramp {
                    (BoxShader::Whole, 0)
                } else {
                    (shader, if is_cut { ahead as u32 } else { 0 })
                };
                if (way, slots.start) == (last, run.end) {
                    run.end = slots.end;
                } else {
                    let before = std::mem::replace(&mut run, slots);
                    let (shader, ahead) = std::mem::replace(&mut last, way);
                    if !before.is_empty() {
                        draw(shader, ahead, before);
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

pub(crate) fn keeps_occlusion(place: &Placement) -> bool {
    let [_, b, c, _] = place.transform.matrix;
    place.opacity >= 1.0 && [b, c] == [0.0; 2] && !place.has_round_clip()
}

/// Where a frame starts: after the last box that covers the viewport, whose color becomes the clear
/// color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameBackdrop {
    pub layer: usize,
    slot: u32,
    pub clear: Rgba,
}

impl FrameBackdrop {
    /// Finds the topmost box that covers the viewport. A layer that hides nothing is `None`.
    pub fn find<'a, L>(viewport: Viewport, clear: Rgba, layers: L) -> Self
    where
        L: DoubleEndedIterator<Item = Option<(&'a BoxPlan, &'a Placement)>> + ExactSizeIterator,
    {
        let mut layers = layers.enumerate().rev();
        let found = layers.find_map(|(layer, shown)| {
            let (plan, place) = shown?;
            let (slot, clear) = plan.backdrop(viewport, place)?;
            let slot = slot + 1;
            Some(Self { layer, slot, clear })
        });
        let (layer, slot) = (0, 0);
        found.unwrap_or(Self { layer, slot, clear })
    }

    /// Returns the first slot of a layer to draw.
    pub fn slot(&self, layer: usize) -> u32 {
        if layer == self.layer { self.slot } else { 0 }
    }
}

#[derive(Clone, Copy)]
struct PagePlan {
    rich: u64,
    whole: u64,
    cut: u64,
    ahead: u8,
    has_uneven_corners: bool,
    low: [f32; 2],
    high: [f32; 2],
}

#[derive(Clone, Copy, Default)]
struct BoxCost {
    shader: BoxShader,
    pixels: f32,
    hidden: f32,
    is_beyond: bool,
}

impl BoxCost {
    fn cost(&self, way: usize) -> f32 {
        let (shader, is_cut) = VARIANTS[way];
        if !shader.draws(self.shader) {
            return f32::INFINITY;
        }
        match is_cut && self.pixels > 0.0 {
            false => self.pixels * PIXEL_COST[shader as usize],
            true if self.is_beyond => self.pixels * PIXEL_COST[self.shader as usize],
            true => (self.pixels - self.hidden) * PIXEL_COST[shader as usize] + SPLIT_COST,
        }
    }
}

impl PagePlan {
    const EMPTY: Self = Self {
        rich: 0,
        whole: 0,
        cut: 0,
        ahead: 0,
        has_uneven_corners: false,
        low: [f32::INFINITY; 2],
        high: [f32::NEG_INFINITY; 2],
    };

    fn new(sketch: &PageSummary, rects: &[Rect], styles: &[QuadStyle], viewport: Viewport) -> Self {
        let density = viewport.scale * viewport.scale;
        let page = Self {
            low: sketch.low,
            high: sketch.high,
            ..Self::EMPTY
        };
        let is_simple = !sketch.has_others && sketch.largest * density <= SWITCH_COST;
        if is_simple {
            page
        } else {
            page.with_shaders(rects, styles, density)
        }
    }

    fn with_shaders(mut self, rects: &[Rect], styles: &[QuadStyle], density: f32) -> Self {
        let mut boxes = [BoxCost::default(); PAGE_SLOTS];
        let (mut most, mut least, mut largest) = (BoxShader::Plain, BoxShader::Whole, 0.0_f32);
        for (slot, (rect, style)) in rects.iter().zip(styles).enumerate() {
            if rect.w.max(rect.h) <= 0.0 || style.is_transparent() {
                continue;
            }
            let [low, high] = painted_bounds(rect, style);
            let shader = BoxShader::for_box(rect, style);
            self.has_uneven_corners |= style.radii().alike().is_none();
            for side in 0..2 {
                self.low[side] = self.low[side].min(low[side]);
                self.high[side] = self.high[side].max(high[side]);
            }
            let pixels = (high[0] - low[0]) * (high[1] - low[1]) * density;
            boxes[slot] = BoxCost {
                shader,
                pixels,
                ..BoxCost::default()
            };
            (most, least) = (most.max(shader), least.min(shader));
            largest = largest.max(pixels);
        }
        if largest > SWITCH_COST {
            self.ahead = find_occluders(rects, styles, density, &mut boxes);
        }
        if most == least && self.ahead == 0 && most != BoxShader::Ramp {
            match most {
                BoxShader::Rich => self.rich = u64::MAX,
                BoxShader::Whole => self.whole = u64::MAX,
                BoxShader::Plain | BoxShader::Ramp => {}
            }
        } else if most > BoxShader::Plain || self.ahead > 0 {
            let ways = if self.ahead > 0 {
                VARIANTS.len()
            } else {
                UNCUT_VARIANTS
            };
            for (slot, way) in cheapest_variants(&boxes, ways).into_iter().enumerate() {
                let (shader, is_cut) = VARIANTS[way];
                let is_ramp = shader == BoxShader::Ramp;
                self.rich |= u64::from(is_ramp || shader == BoxShader::Rich) << slot;
                self.whole |= u64::from(is_ramp || shader == BoxShader::Whole) << slot;
                self.cut |= u64::from(is_cut) << slot;
            }
        }
        self
    }

    fn run_at(&self, slot: usize) -> (BoxShader, bool, usize) {
        let masks = [self.rich, self.whole, self.cut].map(|mask| mask >> slot);
        let [is_rich, is_whole, is_cut] = masks.map(|mask| mask & 1 == 1);
        let alike = masks.map(|mask| if mask & 1 == 1 { mask } else { !mask });
        let shader = match (is_rich, is_whole) {
            (true, true) => BoxShader::Ramp,
            (true, false) => BoxShader::Rich,
            (false, true) => BoxShader::Whole,
            (false, false) => BoxShader::Plain,
        };
        let length = (alike[0] & alike[1] & alike[2]).trailing_ones();
        (shader, is_cut, length as usize)
    }

    fn is_in(&self, sight: Rect) -> bool {
        self.low[0] < sight.x + sight.w
            && self.high[0] > sight.x
            && self.low[1] < sight.y + sight.h
            && self.high[1] > sight.y
    }
}

struct PageSummary {
    low: [f32; 2],
    high: [f32; 2],
    widest: f32,
    tallest: f32,
    largest: f32,
    has_others: bool,
}

impl PageSummary {
    fn new(rects: &[Rect], styles: &[QuadStyle]) -> Self {
        let mut ends = [f32::INFINITY; 4];
        let (mut sizes, mut has_others) = ([0.0_f32; 4], false);
        for (Rect { x, y, w, h }, style) in rects.iter().zip(styles) {
            let is_seen = (*w > 0.0) || (*h > 0.0) & !style.is_transparent();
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

fn painted_bounds(rect: &Rect, style: &QuadStyle) -> [[f32; 2]; 2] {
    let reach = style.shadow_margin();
    let low = [rect.x - reach, rect.y - reach];
    [low, [rect.x + rect.w + reach, rect.y + rect.h + reach]]
}

fn find_occluders(
    rects: &[Rect],
    styles: &[QuadStyle],
    density: f32,
    boxes: &mut [BoxCost; PAGE_SLOTS],
) -> u8 {
    let mut parts = [None; PAGE_SLOTS];
    for (part, (rect, style)) in parts.iter_mut().zip(rects.iter().zip(styles)) {
        *part = style.opaque_rect(*rect);
    }
    let hidden = |slot: usize, by: usize| {
        let Some(Rect { x, y, w, h }) = parts.get(by).copied().flatten() else {
            return 0.0;
        };
        let [low, high] = painted_bounds(&rects[slot], &styles[slot]);
        let across = high[0].min(x + w) - low[0].max(x);
        let down = high[1].min(y + h) - low[1].max(y);
        across.max(0.0) * down.max(0.0) * density
    };
    let mut saved = [0.0_f32; MAX_LOOKAHEAD + 1];
    for (slot, need) in boxes.iter().enumerate() {
        if need.pixels > SWITCH_COST {
            for (ahead, saved) in saved.iter_mut().enumerate().skip(1) {
                *saved += hidden(slot, slot + ahead) * PIXEL_COST[need.shader as usize];
            }
        }
    }
    let mut ahead = 0;
    for (at, by) in saved.iter().enumerate() {
        if *by > saved[ahead].max(SWITCH_COST) {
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

fn cheapest_variants(boxes: &[BoxCost; PAGE_SLOTS], ways: usize) -> [usize; PAGE_SLOTS] {
    let least = |costs: &[f32]| {
        let mut least = 0;
        for way in 1..costs.len() {
            if costs[way] < costs[least] {
                least = way;
            }
        }
        least
    };
    let mut costs = [0.0; VARIANTS.len()];
    let mut before = [[0; VARIANTS.len()]; PAGE_SLOTS];
    for (from, need) in before.iter_mut().zip(boxes) {
        let other = least(&costs[..ways]);
        let changed = costs[other] + SWITCH_COST;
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

    fn cost(boxes: &[BoxCost], ways: &[usize]) -> f32 {
        let pixels = (boxes.iter().zip(ways)).map(|(need, way)| need.cost(*way));
        let changes = ways.windows(2).filter(|pair| pair[0] != pair[1]).count();
        pixels.sum::<f32>() + changes as f32 * SWITCH_COST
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
            let ways = [UNCUT_VARIANTS, VARIANTS.len()][round % 2];
            let mut boxes = [BoxCost::default(); PAGE_SLOTS];
            for need in &mut boxes[..BOXES] {
                let pixels = below(40_000) as f32;
                *need = BoxCost {
                    shader: BoxShader::ALL[below(4) as usize],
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
            let found = cost(taken, &cheapest_variants(&boxes, ways)[..BOXES]);
            assert!(
                (found - least).abs() < 1.0,
                "round {round}: {found}, {least}"
            );
        }
    }
}
