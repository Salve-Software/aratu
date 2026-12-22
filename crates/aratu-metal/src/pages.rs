//! Text runs composed in their color on shared surfaces (ADR-0031).

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::ptr::NonNull;

use aratu_scene::{Atlas, Rgba, Shelves};
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFRetained, CFType, CGPoint, CGRect, CGSize};
use objc2_io_surface::{IOSurfaceLockOptions, IOSurfaceRef};
use objc2_quartz_core::CALayer;

use crate::fence::Fence;
use crate::surface::bgra_surface;

// As wide as a line on a phone's display.
const PAGE_WIDTH: u32 = 1280;
// Keeps filtering from mixing a run with its neighbors.
const MARGIN: u32 = 1;
pub(crate) const MAX_RUN_WIDTH: u32 = PAGE_WIDTH - 2 * MARGIN;
const ROW_STEP: u32 = 64;
const MAX_ROWS: u32 = 8192;
const SPARE_TEXELS: u64 = 128 * 1024;
const RECLAIM_DIVISOR: u64 = 16;
// Syncs after which a compositor that shows nothing is no longer waited for.
const MAX_FENCE_SYNCS: u32 = 8;
const LOCK_OPTIONS: IOSurfaceLockOptions = IOSurfaceLockOptions::empty();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RunGlyph {
    pub(crate) region: [u16; 4],
    pub(crate) at: [u16; 2],
}

fn hash_of(color: Rgba, letters: &[RunGlyph]) -> u64 {
    let mix =
        |hash: u64, part: u64| (hash.rotate_left(5) ^ part).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let four = |parts: [u16; 4]| {
        let [a, b, c, d] = parts.map(u64::from);
        a | b << 16 | c << 32 | d << 48
    };
    let mut hash = u64::from(u32::from_le_bytes(color.0));
    for letter in letters {
        let [x, y] = letter.at;
        hash = mix(mix(hash, four(letter.region)), four([x, y, 0, 0]));
    }
    hash ^ hash >> 32
}

#[derive(Default)]
struct IdentityHasher(u64);

impl Hasher for IdentityHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, _: &[u8]) {
        unreachable!("only `u64` keys");
    }

    fn write_u64(&mut self, key: u64) {
        self.0 = key;
    }
}

#[derive(Clone, Copy)]
pub(crate) struct RunContent<'a> {
    pub(crate) color: Rgba,
    pub(crate) glyphs: &'a [RunGlyph],
    pub(crate) size: [u32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RunPlace {
    page: usize,
    region: [u16; 4],
}

struct RunImage {
    hash: u64,
    color: Rgba,
    letters: Box<[RunGlyph]>,
    place: RunPlace,
    nodes: u32,
    leaving: bool,
}

struct Page {
    surface: CFRetained<IOSurfaceRef>,
    size: (u32, u32),
    shelves: Shelves,
    used_texels: u64,
    locked: bool,
    closing: bool,
}

pub(crate) fn padded_texels([width, height]: [u32; 2]) -> u64 {
    u64::from(width + 1) * u64::from(height + 1)
}

fn region_texels([_, _, width, height]: [u16; 4]) -> u64 {
    padded_texels([width, height].map(u32::from))
}

impl Page {
    fn new(across: u32, rows: u32) -> Option<Self> {
        Some(Self {
            surface: bgra_surface(across, rows)?,
            size: (across, rows),
            shelves: Shelves::new(across - 2 * MARGIN, rows - 2 * MARGIN),
            used_texels: 0,
            locked: false,
            closing: false,
        })
    }

    fn padded_texels(&self) -> u64 {
        let (across, down) = self.size;
        u64::from(across) * u64::from(down)
    }

    fn lock(&mut self) -> bool {
        if !self.locked {
            // SAFETY: a null seed is allowed.
            self.locked = unsafe { self.surface.lock(LOCK_OPTIONS, std::ptr::null_mut()) } == 0;
        }
        self.locked
    }

    fn allocate(&mut self, [width, height]: [u32; 2]) -> Option<[u16; 4]> {
        if self.closing || !self.lock() {
            return None;
        }
        let [x, y, width, height] = self.shelves.allocate(width, height)?;
        let region = [x + MARGIN as u16, y + MARGIN as u16, width, height];
        self.used_texels += region_texels(region);
        Some(region)
    }

    fn release(&mut self, region: [u16; 4]) {
        let [x, y, width, height] = region;
        let shelved = [x - MARGIN as u16, y - MARGIN as u16, width, height];
        self.shelves.release(shelved);
        self.used_texels -= region_texels(region);
    }

    fn row(&mut self, [x, y]: [usize; 2], width: usize) -> &mut [Texel] {
        let (across, down) = self.size;
        assert!(self.locked && x + width <= across as usize && y < down as usize);
        let stride = self.surface.bytes_per_row();
        let base: NonNull<u8> = self.surface.base_address().cast();
        // SAFETY: the row is inside the locked surface, checked above, and `self` is borrowed
        // mutably.
        unsafe {
            let first = base.as_ptr().add(y * stride + x * 4).cast();
            std::slice::from_raw_parts_mut(first, width)
        }
    }

    fn clear(&mut self, region: [u16; 4]) {
        let [x, y, width, height] = region.map(usize::from);
        for row in y - 1..=y + height {
            self.row([x - 1, row], width + 2).fill([0; 4]);
        }
    }

    fn unlock(&mut self) {
        if std::mem::take(&mut self.locked) {
            // SAFETY: the surface was locked with these same options.
            unsafe { self.surface.unlock(LOCK_OPTIONS, std::ptr::null_mut()) };
        }
    }
}

pub(crate) struct Pages {
    pages: Vec<Option<Page>>,
    pictures: Vec<RunImage>,
    vacant: Vec<u32>,
    index: HashMap<u64, u32, BuildHasherDefault<IdentityHasher>>,
    leaving: Vec<u32>,
    released: Vec<RunPlace>,
    behind_fence: Vec<RunPlace>,
    fence_syncs: u32,
    fence: Option<Fence>,
    is_fence_raised: bool,
    opacities: Vec<u8>,
}

impl Pages {
    pub(crate) fn new(root: &CALayer) -> Self {
        Self {
            pages: Vec::new(),
            pictures: Vec::new(),
            vacant: Vec::new(),
            index: HashMap::default(),
            leaving: Vec::new(),
            released: Vec::new(),
            behind_fence: Vec::new(),
            fence_syncs: 0,
            fence: Fence::new(root),
            is_fence_raised: false,
            opacities: Vec::new(),
        }
    }

    pub(crate) fn begin_sync(&mut self) {
        if self.behind_fence.is_empty() {
            return;
        }
        self.fence_syncs += 1;
        let passed = self.is_fence_raised && self.fence.as_ref().is_some_and(Fence::is_passed);
        if !passed && self.fence_syncs <= MAX_FENCE_SYNCS {
            return;
        }
        for place in self.behind_fence.drain(..) {
            if let Some(page) = &mut self.pages[place.page] {
                page.release(place.region);
            }
        }
        self.fence_syncs = 0;
    }

    pub(crate) fn forget_glyphs(&mut self) {
        self.index.clear();
    }

    pub(crate) fn acquire(
        &mut self,
        atlas: &Atlas,
        run: RunContent,
        near: Option<usize>,
        ahead: u64,
    ) -> Option<u32> {
        let hash = hash_of(run.color, run.glyphs);
        if let Some(&id) = self.index.get(&hash) {
            let picture = &mut self.pictures[id as usize];
            if picture.color == run.color && *picture.letters == *run.glyphs {
                picture.nodes += 1;
                return Some(id);
            }
        }
        let place = self.allocate(run.size, near, ahead)?;
        self.compose(atlas, run, place);
        let picture = RunImage {
            hash,
            color: run.color,
            letters: run.glyphs.into(),
            place,
            nodes: 1,
            leaving: false,
        };
        let id = match self.vacant.pop() {
            Some(id) => {
                self.pictures[id as usize] = picture;
                id
            }
            None => {
                self.pictures.push(picture);
                self.pictures.len() as u32 - 1
            }
        };
        self.index.insert(hash, id);
        Some(id)
    }

    pub(crate) fn release(&mut self, picture: u32) {
        let left = &mut self.pictures[picture as usize];
        left.nodes -= 1;
        if left.nodes == 0 && !left.leaving {
            left.leaving = true;
            self.leaving.push(picture);
        }
    }

    pub(crate) fn page_of(&self, picture: u32) -> usize {
        self.pictures[picture as usize].place.page
    }

    pub(crate) fn show(&self, node: &CALayer, picture: u32, replace: bool) {
        let place = self.pictures[picture as usize].place;
        let Some(page) = &self.pages[place.page] else {
            return;
        };
        if replace {
            let contents: &CFType = &page.surface;
            let contents: &AnyObject = contents.as_ref();
            // SAFETY: an `IOSurface` is one of the object types a layer accepts as its contents.
            unsafe { node.setContents(Some(contents)) };
        }
        let [x, y, width, height] = place.region.map(f64::from);
        let (across, down) = (f64::from(page.size.0), f64::from(page.size.1));
        node.setContentsRect(CGRect {
            origin: CGPoint {
                x: x / across,
                y: y / down,
            },
            size: CGSize {
                width: width / across,
                height: height / down,
            },
        });
    }

    pub(crate) fn end_sync(&mut self) -> Option<usize> {
        let mut leaving = std::mem::take(&mut self.leaving);
        for id in leaving.drain(..) {
            let picture = &mut self.pictures[id as usize];
            picture.leaving = false;
            if picture.nodes == 0 {
                self.released.push(picture.place);
                self.remove(id);
            }
        }
        self.leaving = leaving;
        let closed = self.page_to_close();
        if let Some(page) = closed {
            self.close_page(page);
        }
        let gone: u64 = self
            .released
            .iter()
            .map(|place| region_texels(place.region))
            .sum();
        if self.behind_fence.is_empty() && gone * RECLAIM_DIVISOR > self.open_texels() {
            std::mem::swap(&mut self.released, &mut self.behind_fence);
            self.is_fence_raised = self.fence.as_mut().is_some_and(Fence::raise);
        }
        for page in self.pages.iter_mut().flatten() {
            page.unlock();
        }
        closed
    }

    fn remove(&mut self, id: u32) {
        let picture = &mut self.pictures[id as usize];
        picture.letters = Box::default();
        if self.index.get(&picture.hash) == Some(&id) {
            self.index.remove(&picture.hash);
        }
        self.vacant.push(id);
    }

    fn allocate(&mut self, size: [u32; 2], near: Option<usize>, ahead: u64) -> Option<RunPlace> {
        for page in near.into_iter().chain(0..self.pages.len()) {
            if let Some(open) = &mut self.pages[page]
                && let Some(region) = open.allocate(size)
            {
                return Some(RunPlace { page, region });
            }
        }
        let page = self.open_page(size, ahead)?;
        let region = self.pages[page].as_mut()?.allocate(size)?;
        Some(RunPlace { page, region })
    }

    fn open_page(&mut self, [width, height]: [u32; 2], ahead: u64) -> Option<usize> {
        let held: u64 = self
            .pages
            .iter()
            .flatten()
            .map(|page| page.used_texels)
            .sum();
        let wanted = match held {
            0 => ahead * 7 / 4,
            _ => ahead.max(held / 8) * 5 / 4,
        };
        let across = PAGE_WIDTH.max((width + 2 * MARGIN).next_power_of_two());
        let rows = wanted.div_ceil(u64::from(across)) as u32;
        let rows = rows.min(MAX_ROWS).max(height) + 2 * MARGIN;
        let page = Page::new(across, rows.next_multiple_of(ROW_STEP))?;
        let vacant = self.pages.iter().position(Option::is_none);
        let at = vacant.unwrap_or(self.pages.len());
        if at == self.pages.len() {
            self.pages.push(None);
        }
        self.pages[at] = Some(page);
        Some(at)
    }

    fn page_to_close(&self) -> Option<usize> {
        let pages = || self.pages.iter().flatten();
        let open = self.open_texels();
        let held: u64 = pages().map(|page| page.used_texels).sum();
        if open <= held * 3 + SPARE_TEXELS {
            return None;
        }
        let pages = self.pages.iter().enumerate();
        let pages = pages.filter_map(|(at, page)| Some((at, page.as_ref()?.used_texels)));
        pages.min_by_key(|(_, held)| *held).map(|(at, _)| at)
    }

    fn close_page(&mut self, closing: usize) {
        let Some(page) = &mut self.pages[closing] else {
            return;
        };
        page.closing = page.lock();
        if !page.closing {
            return;
        }
        let mut ahead = page.used_texels;
        for id in 0..self.pictures.len() {
            let RunImage { place, nodes, .. } = self.pictures[id];
            if nodes == 0 || place.page != closing {
                continue;
            }
            let [_, _, width, height] = place.region.map(u32::from);
            let Some(next) = self.allocate([width, height], None, ahead) else {
                if let Some(page) = &mut self.pages[closing] {
                    page.closing = false;
                }
                return;
            };
            ahead = ahead.saturating_sub(region_texels(place.region));
            self.move_image(place, next);
            self.pictures[id].place = next;
        }
        let elsewhere = |place: &RunPlace| place.page != closing;
        self.released.retain(elsewhere);
        self.behind_fence.retain(elsewhere);
        self.pages[closing] = None;
    }

    fn move_image(&mut self, from: RunPlace, to: RunPlace) {
        let Ok([Some(old), Some(new)]) = self.pages.get_disjoint_mut([from.page, to.page]) else {
            return;
        };
        let [x, y, width, height] = from.region.map(usize::from);
        let [to_x, to_y, ..] = to.region.map(usize::from);
        new.clear(to.region);
        for row in 0..height {
            let line = old.row([x, y + row], width);
            new.row([to_x, to_y + row], width).copy_from_slice(line);
        }
    }

    fn compose(&mut self, atlas: &Atlas, run: RunContent, place: RunPlace) {
        let Some(page) = &mut self.pages[place.page] else {
            return;
        };
        let across = atlas.size().0 as usize;
        let [left, top, wide, tall] = place.region.map(usize::from);
        let Rgba([.., alpha]) = run.color;
        let opacities = &mut self.opacities;
        opacities.clear();
        opacities.resize(wide * tall, 0);
        for letter in run.glyphs {
            let [from_x, from_y, width, height] = letter.region.map(usize::from);
            let [x, y] = letter.at.map(usize::from);
            let (width, height) = (width.min(wide - x), height.min(tall - y));
            for row in 0..height {
                let coverage = &atlas.pixels()[(from_y + row) * across + from_x..][..width];
                blend_over(
                    &mut opacities[(y + row) * wide + x..][..width],
                    coverage,
                    alpha,
                );
            }
        }
        for beyond in [top - 1, top + tall] {
            page.row([left - 1, beyond], wide + 2).fill([0; 4]);
        }
        for (row, opacities) in (top..).zip(opacities.chunks_exact(wide)) {
            let line = page.row([left - 1, row], wide + 2);
            (line[0], line[wide + 1]) = ([0; 4], [0; 4]);
            colorize(&mut line[1..=wide], opacities, run.color);
        }
    }

    pub(crate) fn open_texels(&self) -> u64 {
        self.pages.iter().flatten().map(Page::padded_texels).sum()
    }
}

type Texel = [u8; 4];

fn multiply(value: u8, of: u8) -> u8 {
    let product = u16::from(value) * u16::from(of) + 128;
    ((product + (product >> 8)) >> 8) as u8
}

fn blend_over(opacities: &mut [u8], coverage: &[u8], alpha: u8) {
    for (under, &coverage) in opacities.iter_mut().zip(coverage) {
        let over = multiply(coverage, alpha);
        *under = over + multiply(*under, 255 - over);
    }
}

fn colorize(texels: &mut [Texel], opacities: &[u8], Rgba([red, green, blue, _]): Rgba) {
    for (texel, &opacity) in texels.iter_mut().zip(opacities) {
        *texel = [
            multiply(blue, opacity),
            multiply(green, opacity),
            multiply(red, opacity),
            opacity,
        ];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgba = Rgba::rgb(255, 0, 0);
    const SIDE: u32 = 30;

    fn letter(atlas: &mut Atlas, size: u32) -> RunGlyph {
        let region = atlas.allocate(size, size).expect("room in the atlas");
        atlas.write(region, &vec![255; (size * size) as usize]);
        RunGlyph { region, at: [0, 0] }
    }

    fn pages() -> Pages {
        Pages::new(&CALayer::new())
    }

    fn run(color: Rgba, letters: &[RunGlyph], size: [u32; 2]) -> RunContent<'_> {
        RunContent {
            color,
            glyphs: letters,
            size,
        }
    }

    fn fill(
        pages: &mut Pages,
        atlas: &Atlas,
        square: RunGlyph,
        colors: std::ops::Range<u32>,
    ) -> Vec<u32> {
        let mut ahead = u64::from(colors.end - colors.start) * padded_texels([SIDE; 2]);
        let shown = colors.map(|color| {
            let [red, green, ..] = color.to_le_bytes();
            let color = Rgba::rgb(red, green, 9);
            let picture = pages.acquire(atlas, run(color, &[square], [SIDE; 2]), None, ahead);
            ahead -= padded_texels([SIDE; 2]);
            picture.expect("a surface")
        });
        shown.collect()
    }

    #[test]
    fn a_run_is_put_together_once_in_each_color() {
        let mut atlas = Atlas::new(64, 64);
        let a = letter(&mut atlas, 8);
        let b = RunGlyph {
            at: [9, 0],
            ..letter(&mut atlas, 8)
        };
        let mut pages = pages();
        let mut take = |color, letters: &[RunGlyph], size| {
            let run = run(color, letters, size);
            pages.acquire(&atlas, run, None, 0).expect("a surface")
        };

        let red = take(RED, &[a, b], [17, 8]);
        let blue = take(Rgba::rgb(0, 0, 255), &[a, b], [17, 8]);
        let alone = take(RED, &[a], [8, 8]);

        assert!(red != blue && red != alone && blue != alone);
        assert_eq!(take(RED, &[a, b], [17, 8]), red);
        assert_eq!(pages.open_texels(), u64::from(PAGE_WIDTH * ROW_STEP));
    }

    #[test]
    fn runs_that_leave_make_room_for_the_next_ones() {
        let mut atlas = Atlas::new(64, 64);
        let square = letter(&mut atlas, SIDE);
        let mut pages = pages();
        let mut shown = fill(&mut pages, &atlas, square, 0..64);
        pages.end_sync();
        let first = pages.open_texels();

        for round in 1..400 {
            pages.begin_sync();
            for picture in shown.drain(..16) {
                pages.release(picture);
            }
            let next = round * 100;
            shown.extend(fill(&mut pages, &atlas, square, next..next + 16));
            pages.end_sync();
        }

        assert_eq!(first, 1280 * 128, "three quarters more than what is shown");
        let open = pages.open_texels();
        assert!(open <= first * 4, "{open} texels after 6,400 runs");
    }

    #[test]
    fn a_page_left_almost_empty_is_given_up_and_its_runs_move() {
        let mut atlas = Atlas::new(64, 64);
        let square = letter(&mut atlas, SIDE);
        let mut pages = pages();
        let screen = fill(&mut pages, &atlas, square, 0..32);
        assert_eq!(pages.end_sync(), None);
        let next = fill(&mut pages, &atlas, square, 100..400);
        let page = pages.page_of(next[299]);
        assert_ne!(page, pages.page_of(screen[0]));

        for picture in &next[..299] {
            pages.release(*picture);
        }
        assert_eq!(pages.end_sync(), None, "the compositor may still show them");
        for _ in 0..=MAX_FENCE_SYNCS {
            pages.begin_sync();
        }

        assert_eq!(pages.end_sync(), Some(page));
        assert_eq!(pages.page_of(next[299]), pages.page_of(screen[0]));
        let place = pages.pictures[next[299] as usize].place;
        let [x, y, ..] = place.region.map(usize::from);
        let page = pages.pages[place.page].as_mut().expect("open");
        assert!(page.lock());
        let last = [9, 1, 143, 255];
        let row = page.row([x, y], SIDE as usize);
        assert_eq!(row, [last; SIDE as usize], "its texels went along");
        page.unlock();
    }

    #[test]
    fn a_run_wider_than_a_page_gets_one_that_holds_it() {
        let mut atlas = Atlas::new(2048, 2048);
        let huge = letter(&mut atlas, 1500);
        let mut pages = pages();
        let found = pages.acquire(&atlas, run(RED, &[huge], [1500, 1500]), None, 0);
        assert!(found.is_some());
        assert_eq!(pages.open_texels(), 2048 * 1536);
    }

    #[test]
    #[ignore = "prints timings: cargo test --release -p aratu-metal time_text -- --ignored --nocapture"]
    fn time_text_put_on_pages() {
        let mut atlas = Atlas::new(1024, 1024);
        let mut letters = Vec::new();
        for at in 0..50_u16 {
            let region = atlas.allocate(16, 24).expect("room in the atlas");
            let coverage = |texel: u16| match (texel + at) % 7 {
                0..3 => 0,
                3..5 => 255,
                part => (part * 40) as u8,
            };
            atlas.write(region, &(0..16 * 24).map(coverage).collect::<Vec<_>>());
            let at = [at * 15, 0];
            letters.push(RunGlyph { region, at });
        }
        let size = [49 * 15 + 16, 24];
        let mut pages = pages();
        for round in 0..6 {
            let started = std::time::Instant::now();
            for color in 0..400 {
                let color = Rgba::rgb(round, (color / 256) as u8, (color % 256) as u8);
                let picture = pages.acquire(&atlas, run(color, &letters, size), None, 0);
                pages.release(picture.expect("a surface"));
            }
            let spent = started.elapsed();
            pages.end_sync();
            for _ in 0..=MAX_FENCE_SYNCS {
                pages.begin_sync();
            }
            let texels = f64::from(400 * size[0] * size[1]);
            println!("{:.2} ns a texel", spent.as_nanos() as f64 / texels);
        }
    }

    #[test]
    fn letters_that_overlap_blend_as_if_drawn_one_after_the_other() {
        let laid = |layers: &[u8], alpha: u8| {
            let mut opacities = [0; 20];
            for coverage in layers {
                blend_over(&mut opacities, &[*coverage; 20], alpha);
            }
            let mut texels = [Texel::default(); 20];
            colorize(&mut texels, &opacities, Rgba([200, 0, 0, alpha]));
            assert_eq!(texels, [texels[0]; 20]);
            texels[0]
        };
        assert_eq!(laid(&[128], 255), [0, 0, 100, 128]);
        assert_eq!(laid(&[255], 128), [0, 0, 100, 128]);
        assert_eq!(laid(&[128, 0], 255), [0, 0, 100, 128]);
        assert_eq!(laid(&[128, 255], 255), [0, 0, 200, 255]);
        assert_eq!(laid(&[128, 128], 255), [0, 0, 151, 192], "half of the rest");
        assert_eq!(laid(&[255, 255], 128), [0, 0, 151, 192]);
    }

    #[test]
    fn a_share_is_rounded_to_the_nearest() {
        for value in 0..=255_u8 {
            for of in 0..=255_u8 {
                let exact = f64::from(value) * f64::from(of) / 255.0;
                assert_eq!(multiply(value, of), exact.round() as u8, "{value} of {of}");
            }
        }
    }
}
