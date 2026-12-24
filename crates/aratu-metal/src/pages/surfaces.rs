//! Pages that are surfaces, which the compositor reads without a copy.

use std::cmp::Reverse;
use std::ptr::NonNull;

use aratu_scene::{Atlas, Shelves};
use objc2::Message;
use objc2::rc::Retained;
use objc2_core_foundation::{CFRetained, CFType, CGPoint, CGRect, CGSize};
use objc2_io_surface::{IOSurfaceLockOptions, IOSurfaceRef};
use objc2_quartz_core::CALayer;

use super::compose::{Texel, Texels, compose};
use super::pictures::Pictures;
use super::{LEAST_PAGE, MARGIN, NewText, RunContent, RunPlace, padded_texels};
use crate::fence::Fence;
use crate::surface::bgra_surface;

const ROW_STEP: u32 = 16;
const MAX_ROWS: u32 = 8192;
const SPARE_TEXELS: u64 = 128 * 1024;
const RECLAIM_DIVISOR: u64 = 16;
// Syncs after which a compositor that shows nothing is no longer waited for.
const MAX_FENCE_SYNCS: u32 = 8;
const LOCK_OPTIONS: IOSurfaceLockOptions = IOSurfaceLockOptions::empty();

struct Page {
    surface: Option<CFRetained<IOSurfaceRef>>,
    size: (u32, u32),
    shelves: Shelves,
    used_texels: u64,
    locked: bool,
    closing: bool,
}

fn region_texels([_, _, width, height]: [u16; 4]) -> u64 {
    padded_texels([width, height].map(u32::from))
}

// A page whose runs have their places but no texels: it gets the size that they turn out to need.
struct Draft {
    page: usize,
    across: u32,
    shelves: Shelves,
    runs: Vec<u32>,
    used_texels: u64,
}

impl Draft {
    fn allocate(&mut self, [width, height]: [u32; 2]) -> Option<RunPlace> {
        let region = place_in(&mut self.shelves, [width, height])?;
        self.used_texels += region_texels(region);
        Some(RunPlace {
            page: self.page,
            region,
        })
    }
}

fn place_in(shelves: &mut Shelves, [width, height]: [u32; 2]) -> Option<[u16; 4]> {
    let [x, y, width, height] = shelves.allocate(width, height)?;
    Some([x + MARGIN as u16, y + MARGIN as u16, width, height])
}

impl Page {
    fn new(across: u32, rows: u32) -> Self {
        let rows = (rows + 2 * MARGIN).next_multiple_of(ROW_STEP);
        Self {
            surface: bgra_surface(across, rows),
            size: (across, rows),
            shelves: Shelves::new(across - 2 * MARGIN, rows - 2 * MARGIN),
            used_texels: 0,
            locked: false,
            closing: false,
        }
    }

    fn padded_texels(&self) -> u64 {
        let (across, down) = self.size;
        u64::from(across) * u64::from(down)
    }

    fn lock(&mut self) -> bool {
        if let Some(surface) = self.surface.as_ref().filter(|_| !self.locked) {
            // SAFETY: a null seed is allowed.
            self.locked = unsafe { surface.lock(LOCK_OPTIONS, std::ptr::null_mut()) } == 0;
        }
        self.locked
    }

    fn allocate(&mut self, [width, height]: [u32; 2]) -> Option<[u16; 4]> {
        if self.closing || !self.lock() {
            return None;
        }
        let region = place_in(&mut self.shelves, [width, height])?;
        self.used_texels += region_texels(region);
        Some(region)
    }

    fn release(&mut self, region: [u16; 4]) {
        let [x, y, width, height] = region;
        let shelved = [x - MARGIN as u16, y - MARGIN as u16, width, height];
        self.shelves.release(shelved);
        self.used_texels -= region_texels(region);
    }

    fn clear(&mut self, region: [u16; 4]) {
        let [x, y, width, height] = region.map(usize::from);
        for row in y - 1..=y + height {
            self.row([x - 1, row], width + 2).fill([0; 4]);
        }
    }

    fn unlock(&mut self) {
        if std::mem::take(&mut self.locked)
            && let Some(surface) = &self.surface
        {
            // SAFETY: the surface was locked with these same options.
            unsafe { surface.unlock(LOCK_OPTIONS, std::ptr::null_mut()) };
        }
    }
}

impl Texels for Page {
    fn row(&mut self, [x, y]: [usize; 2], width: usize) -> &mut [Texel] {
        let (across, down) = self.size;
        assert!(self.locked && x + width <= across as usize && y < down as usize);
        let surface = self.surface.as_ref().expect("what is locked");
        let stride = surface.bytes_per_row();
        let base: NonNull<u8> = surface.base_address().cast();
        // SAFETY: the row is inside the locked surface, checked above, and `self` is borrowed
        // mutably.
        unsafe {
            let first = base.as_ptr().add(y * stride + x * 4).cast();
            std::slice::from_raw_parts_mut(first, width)
        }
    }
}

pub(crate) struct Pages {
    pages: Vec<Option<Page>>,
    draft: Option<Draft>,
    waiting: Vec<(Retained<CALayer>, u32)>,
    pictures: Pictures,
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
            draft: None,
            waiting: Vec::new(),
            pictures: Pictures::default(),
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
        self.pictures.forget_glyphs();
    }

    pub(crate) fn acquire(
        &mut self,
        atlas: &Atlas,
        run: RunContent,
        near: Option<usize>,
        new: NewText,
    ) -> Option<u32> {
        if let Some(known) = self.pictures.acquire(run) {
            return Some(known);
        }
        if let Some(place) = self.allocate(run.size, near) {
            let page = self.pages[place.page].as_mut()?;
            compose(page, place.region, atlas, run, &mut self.opacities);
            return Some(self.pictures.insert(run, place));
        }
        let place = self.draft_place(atlas, run.size, new)?;
        let picture = self.pictures.insert(run, place);
        self.draft.as_mut()?.runs.push(picture);
        Some(picture)
    }

    fn draft_place(&mut self, atlas: &Atlas, size: [u32; 2], mut new: NewText) -> Option<RunPlace> {
        let place = self.draft.as_mut().and_then(|draft| draft.allocate(size));
        if place.is_some() {
            return place;
        }
        self.finish_draft(atlas);
        new.widest = new.widest.max(size[0]);
        let across = new.page_width();
        let draft = Draft {
            page: self.vacant_page(),
            across,
            shelves: Shelves::new(across - 2 * MARGIN, MAX_ROWS.max(size[1])),
            runs: Vec::new(),
            used_texels: 0,
        };
        self.draft.insert(draft).allocate(size)
    }

    fn finish_draft(&mut self, atlas: &Atlas) {
        let Some(draft) = self.draft.take() else {
            return;
        };
        let shelves = self.arrange(&draft).unwrap_or(draft.shelves);
        let used = shelves.used_height();
        let held: u64 = self
            .pages
            .iter()
            .flatten()
            .map(|page| page.used_texels)
            .sum();
        let least = (held / 8).div_ceil(u64::from(draft.across)) as u32;
        let spare = if held == 0 { used / 2 } else { used / 4 };
        let rows = (used + spare).max(least).max(LEAST_PAGE[1]);
        let mut page = Page::new(draft.across, rows);
        let (_, room) = page.shelves.size();
        page.shelves = shelves;
        page.shelves.set_height(room);
        page.used_texels = draft.used_texels;
        if page.lock() {
            for picture in draft.runs {
                let region = self.pictures.place(picture).region;
                let run = self.pictures.content(picture);
                compose(&mut page, region, atlas, run, &mut self.opacities);
            }
        }
        self.pages[draft.page] = Some(page);
        for (node, picture) in std::mem::take(&mut self.waiting) {
            self.show(&node, picture, true);
        }
    }

    // The tallest first, which takes fewer rows than the order that they came in.
    fn arrange(&mut self, draft: &Draft) -> Option<Shelves> {
        let place_of = |picture: &u32| (self.pictures.place(*picture), *picture);
        let mut runs: Vec<_> = draft.runs.iter().map(place_of).collect();
        runs.sort_unstable_by_key(|(RunPlace { region, .. }, _)| Reverse([region[3], region[2]]));
        let mut shelves = Shelves::new(draft.across - 2 * MARGIN, draft.shelves.used_height());
        for (place, _) in &mut runs {
            let [_, _, width, height] = place.region.map(u32::from);
            place.region = place_in(&mut shelves, [width, height])?;
        }
        for (place, picture) in runs {
            self.pictures.move_to(picture, place);
        }
        Some(shelves)
    }

    fn vacant_page(&mut self) -> usize {
        let drafted = self.draft.as_ref().map(|draft| draft.page);
        let is_vacant = |at: &usize| self.pages[*at].is_none() && Some(*at) != drafted;
        let vacant = (0..self.pages.len()).find(is_vacant);
        vacant.unwrap_or_else(|| {
            self.pages.push(None);
            self.pages.len() - 1
        })
    }

    pub(crate) fn release(&mut self, picture: u32) {
        self.pictures.release(picture);
    }

    pub(crate) fn page_of(&self, picture: u32) -> usize {
        self.pictures.place(picture).page
    }

    pub(crate) fn show(&mut self, node: &CALayer, picture: u32, replace: bool) {
        let place = self.pictures.place(picture);
        let Some(page) = &self.pages[place.page] else {
            self.waiting.push((node.retain(), picture));
            return;
        };
        if replace {
            let contents: Option<&CFType> = page.surface.as_deref().map(AsRef::as_ref);
            // SAFETY: an `IOSurface` is one of the object types a layer accepts as its contents.
            unsafe { node.setContents(contents.map(AsRef::as_ref)) };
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

    pub(crate) fn end_sync(&mut self, atlas: &Atlas) -> Option<usize> {
        self.finish_draft(atlas);
        self.pictures
            .remove_released(|place| self.released.push(place));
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

    fn allocate(&mut self, size: [u32; 2], near: Option<usize>) -> Option<RunPlace> {
        near.into_iter()
            .chain(0..self.pages.len())
            .find_map(|page| {
                let region = self.pages[page].as_mut()?.allocate(size)?;
                Some(RunPlace { page, region })
            })
    }

    fn allocate_moved(&mut self, size: [u32; 2], moving: NewText) -> Option<RunPlace> {
        if let Some(place) = self.allocate(size, None) {
            return Some(place);
        }
        let across = moving.page_width();
        let rows = (moving.texels * 5 / 4).div_ceil(u64::from(across)) as u32;
        let page = self.vacant_page();
        self.pages[page] = Some(Page::new(across, rows.min(MAX_ROWS).max(size[1])));
        self.allocate(size, Some(page))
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
        let leaving = self.pictures.on_page(closing);
        let size_of = |place: &RunPlace| {
            let [_, _, width, height] = place.region.map(u32::from);
            [width, height]
        };
        let mut moving = NewText::default();
        for (_, place) in &leaving {
            moving.add_run(size_of(place));
        }
        for (picture, place) in leaving {
            let Some(next) = self.allocate_moved(size_of(&place), moving) else {
                if let Some(page) = &mut self.pages[closing] {
                    page.closing = false;
                }
                return;
            };
            moving.remove_run(size_of(&place));
            self.move_image(place, next);
            self.pictures.move_to(picture, next);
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

    pub(crate) fn open_texels(&self) -> u64 {
        self.pages.iter().flatten().map(Page::padded_texels).sum()
    }
}

#[cfg(test)]
mod tests {
    use aratu_scene::Rgba;

    use super::super::RunGlyph;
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
        let [.., width, height] = square.region.map(u32::from);
        let size = [width, height];
        let mut new = NewText::default();
        for _ in colors.clone() {
            new.add_run(size);
        }
        let shown = colors.map(|color| {
            let [red, green, ..] = color.to_le_bytes();
            let color = Rgba::rgb(red, green, 9);
            let picture = pages.acquire(atlas, run(color, &[square], size), None, new);
            new.remove_run(size);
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
            let mut new = NewText::default();
            new.add_run(size);
            pages.acquire(&atlas, run, None, new).expect("a surface")
        };

        let red = take(RED, &[a, b], [17, 8]);
        let blue = take(Rgba::rgb(0, 0, 255), &[a, b], [17, 8]);
        let alone = take(RED, &[a], [8, 8]);

        assert!(red != blue && red != alone && blue != alone);
        assert_eq!(take(RED, &[a, b], [17, 8]), red);
        assert_eq!(pages.pages.len(), 1);
    }

    #[test]
    fn runs_that_leave_make_room_for_the_next_ones() {
        let mut atlas = Atlas::new(64, 64);
        let square = letter(&mut atlas, SIDE);
        let mut pages = pages();
        let mut shown = fill(&mut pages, &atlas, square, 0..64);
        pages.end_sync(&atlas);
        let first = pages.open_texels();

        for round in 1..400 {
            pages.begin_sync();
            for picture in shown.drain(..16) {
                pages.release(picture);
            }
            let next = round * 100;
            shown.extend(fill(&mut pages, &atlas, square, next..next + 16));
            pages.end_sync(&atlas);
        }

        assert_eq!(first, 994 * 96, "two shelves of them and half as much more");
        let open = pages.open_texels();
        assert!(open <= first * 5, "{open} texels after 6,400 runs");
    }

    #[test]
    fn a_page_has_room_for_what_is_shown_and_not_for_each_time_it_is() {
        let mut atlas = Atlas::new(1024, 1024);
        let mut pages = pages();
        let size = [400, 30];
        let [name, date] = [(); 2].map(|()| {
            let region = atlas.allocate(size[0], size[1]).expect("room in the atlas");
            RunGlyph { region, at: [0, 0] }
        });
        let mut new = NewText::default();
        (0..200).for_each(|_| new.add_run(size));
        for letters in [[name], [date]].iter().cycle().take(200) {
            pages.acquire(&atlas, run(RED, letters, size), None, new);
            new.remove_run(size);
        }
        pages.end_sync(&atlas);
        assert_eq!(
            pages.open_texels(),
            1_205 * 64,
            "two texts, a hundred times"
        );
    }

    #[test]
    fn runs_go_on_a_new_page_from_the_tallest_to_the_lowest() {
        let mut atlas = Atlas::new(1024, 1024);
        let mut pages = pages();
        let mut new = NewText::default();
        let sizes: Vec<_> = (0..24).map(|at| [600, 20 + at % 2 * 12]).collect();
        for size in &sizes {
            new.add_run(*size);
        }
        let shown = sizes.iter().map(|[width, height]| {
            let region = atlas.allocate(*width, *height).expect("room in the atlas");
            let letters = [RunGlyph { region, at: [0, 0] }];
            let picture = pages.acquire(&atlas, run(RED, &letters, [*width, *height]), None, new);
            picture.expect("a place")
        });
        let shown: Vec<_> = shown.collect();
        pages.end_sync(&atlas);
        let row_of = |at: usize| pages.pictures.place(shown[at]).region[1];
        let tall = (1..24).step_by(2).map(row_of).max();
        let low = (0..24).step_by(2).map(row_of).min();
        assert!(tall < low, "{tall:?} and {low:?}");
        let (_, rows) = pages.pages[0].as_ref().expect("a page").size;
        assert_eq!(rows, 496, "six shelves of 32 and six of 20, and half more");
    }

    #[test]
    fn a_page_left_almost_empty_is_given_up_and_its_runs_move() {
        let mut atlas = Atlas::new(64, 64);
        let square = letter(&mut atlas, SIDE);
        let mut pages = pages();
        let screen = fill(&mut pages, &atlas, square, 0..32);
        assert_eq!(pages.end_sync(&atlas), None);
        let next = fill(&mut pages, &atlas, square, 100..400);
        let page = pages.page_of(next[299]);
        assert_ne!(page, pages.page_of(screen[0]));

        for picture in &next[..299] {
            pages.release(*picture);
        }
        assert_eq!(
            pages.end_sync(&atlas),
            None,
            "the compositor may still show them"
        );
        for _ in 0..=MAX_FENCE_SYNCS {
            pages.begin_sync();
        }

        assert_eq!(pages.end_sync(&atlas), Some(page));
        assert_eq!(pages.page_of(next[299]), pages.page_of(screen[0]));
        let place = pages.pictures.place(next[299]);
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
        let found = pages.acquire(
            &atlas,
            run(RED, &[huge], [1500, 1500]),
            None,
            NewText::default(),
        );
        assert!(found.is_some());
        pages.end_sync(&atlas);
        assert_eq!(pages.open_texels(), 1503 * 2256);
    }

    #[test]
    fn a_page_leaves_nothing_beside_lines_of_one_width() {
        let mut atlas = Atlas::new(1024, 1024);
        let region = atlas.allocate(780, 30).expect("room in the atlas");
        let line = RunGlyph { region, at: [0, 0] };
        let mut pages = pages();
        fill(&mut pages, &atlas, line, 0..30);
        pages.end_sync(&atlas);
        let (across, _) = pages.pages[0].as_ref().expect("a page").size;
        assert_eq!(across, 783);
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
                let picture =
                    pages.acquire(&atlas, run(color, &letters, size), None, NewText::default());
                pages.release(picture.expect("a surface"));
            }
            let spent = started.elapsed();
            pages.end_sync(&atlas);
            for _ in 0..=MAX_FENCE_SYNCS {
                pages.begin_sync();
            }
            let texels = f64::from(400 * size[0] * size[1]);
            println!("{:.2} ns a texel", spent.as_nanos() as f64 / texels);
        }
    }
}
