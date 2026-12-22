//! Runs in their colors, on surfaces the nodes of text show parts of (ADR-0031).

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

/// Texels across a page, unless a run needs more: a line as wide as a phone's display.
const ACROSS: u32 = 1280;
/// Clear texels around a page, so that a run at its edge is filtered as any other.
const MARGIN: u32 = 1;
/// The most texels a run of several glyphs takes across.
pub(crate) const WIDEST: u32 = ACROSS - 2 * MARGIN;
/// Rows of the smallest page, and of each step to a larger one.
const FEWEST_ROWS: u32 = 64;
const MOST_ROWS: u32 = 8192;
/// Texels that may lie idle whatever the runs take.
const SPARE: u64 = 128 * 1024;
/// Part of the pages that has to be left for asking the compositor whether it saw that to pay.
const WORTH: u64 = 16;
/// Syncs after which nobody waits for a compositor that is not looking.
const PATIENCE: u32 = 8;
const OPTIONS: IOSurfaceLockOptions = IOSurfaceLockOptions::empty();

/// A glyph in a run: its region of the atlas, and where the run has its corner, in texels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Letter {
    pub(crate) region: [u16; 4],
    pub(crate) at: [u16; 2],
}

/// Tells runs apart, but for a collision, which a comparison then catches.
fn hash_of(color: Rgba, letters: &[Letter]) -> u64 {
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

/// Keys that are hashes already.
#[derive(Default)]
struct Hashed(u64);

impl Hasher for Hashed {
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

/// What a run looks like, and the texels it takes.
#[derive(Clone, Copy)]
pub(crate) struct Spelling<'a> {
    pub(crate) color: Rgba,
    pub(crate) letters: &'a [Letter],
    pub(crate) size: [u32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    page: usize,
    region: [u16; 4],
}

/// A run that was put together, and how many nodes show it.
struct Picture {
    hash: u64,
    color: Rgba,
    letters: Box<[Letter]>,
    place: Place,
    nodes: u32,
    leaving: bool,
}

struct Page {
    surface: CFRetained<IOSurfaceRef>,
    size: (u32, u32),
    shelves: Shelves,
    held: u64,
    locked: bool,
    closing: bool,
}

/// What a run takes of a page, with the space around it.
pub(crate) fn texels([width, height]: [u32; 2]) -> u64 {
    u64::from(width + 1) * u64::from(height + 1)
}

fn taken([_, _, width, height]: [u16; 4]) -> u64 {
    texels([width, height].map(u32::from))
}

impl Page {
    fn new(across: u32, rows: u32) -> Option<Self> {
        Some(Self {
            surface: bgra_surface(across, rows)?,
            size: (across, rows),
            shelves: Shelves::new(across - 2 * MARGIN, rows - 2 * MARGIN),
            held: 0,
            locked: false,
            closing: false,
        })
    }

    fn texels(&self) -> u64 {
        let (across, down) = self.size;
        u64::from(across) * u64::from(down)
    }

    /// Keeps the page to read and write until `unlock`.
    fn lock(&mut self) -> bool {
        if !self.locked {
            // SAFETY: a null seed is allowed.
            self.locked = unsafe { self.surface.lock(OPTIONS, std::ptr::null_mut()) } == 0;
        }
        self.locked
    }

    /// A region to write in, the page locked; `None` when there is no room, or no more is to come.
    fn allocate(&mut self, [width, height]: [u32; 2]) -> Option<[u16; 4]> {
        if self.closing || !self.lock() {
            return None;
        }
        let [x, y, width, height] = self.shelves.allocate(width, height)?;
        let region = [x + MARGIN as u16, y + MARGIN as u16, width, height];
        self.held += taken(region);
        Some(region)
    }

    fn release(&mut self, region: [u16; 4]) {
        let [x, y, width, height] = region;
        let shelved = [x - MARGIN as u16, y - MARGIN as u16, width, height];
        self.shelves.release(shelved);
        self.held -= taken(region);
    }

    /// Part of a row of a locked page.
    fn row(&mut self, [x, y]: [usize; 2], width: usize) -> &mut [Texel] {
        let (across, down) = self.size;
        assert!(self.locked && x + width <= across as usize && y < down as usize);
        let stride = self.surface.bytes_per_row();
        let base: NonNull<u8> = self.surface.base_address().cast();
        // SAFETY: while locked, the surface maps `down` rows of `stride` bytes at `base`, each at
        // least `across` texels of four bytes, and nothing else in the process holds any of them.
        unsafe {
            let first = base.as_ptr().add(y * stride + x * 4).cast();
            std::slice::from_raw_parts_mut(first, width)
        }
    }

    /// Leaves a region clear, and the texels around it.
    fn wipe(&mut self, region: [u16; 4]) {
        let [x, y, width, height] = region.map(usize::from);
        for row in y - 1..=y + height {
            self.row([x - 1, row], width + 2).fill([0; 4]);
        }
    }

    fn unlock(&mut self) {
        if std::mem::take(&mut self.locked) {
            // SAFETY: the surface was locked with these same options.
            unsafe { self.surface.unlock(OPTIONS, std::ptr::null_mut()) };
        }
    }
}

/// The runs shown, once in each color, and the pages they are on.
pub(crate) struct Pages {
    pages: Vec<Option<Page>>,
    pictures: Vec<Picture>,
    vacant: Vec<u32>,
    index: HashMap<u64, u32, BuildHasherDefault<Hashed>>,
    leaving: Vec<u32>,
    gone: Vec<Place>,
    waiting: Vec<Place>,
    waited: u32,
    fence: Option<Fence>,
    fenced: bool,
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
            gone: Vec::new(),
            waiting: Vec::new(),
            waited: 0,
            fence: Fence::new(root),
            fenced: false,
            opacities: Vec::new(),
        }
    }

    /// Takes back the regions of runs that left, once the compositor has seen them leave.
    pub(crate) fn begin(&mut self) {
        if self.waiting.is_empty() {
            return;
        }
        self.waited += 1;
        let passed = self.fenced && self.fence.as_ref().is_some_and(Fence::is_passed);
        if !passed && self.waited <= PATIENCE {
            return;
        }
        for place in self.waiting.drain(..) {
            if let Some(page) = &mut self.pages[place.page] {
                page.release(place.region);
            }
        }
        self.waited = 0;
    }

    /// The regions of the atlas moved: runs are told apart by the new ones from now on.
    pub(crate) fn forget_letters(&mut self) {
        self.index.clear();
    }

    /// The picture of a run, for one more node; a new one goes to the page `near` if it has room.
    pub(crate) fn take(
        &mut self,
        atlas: &Atlas,
        run: Spelling,
        near: Option<usize>,
        ahead: u64,
    ) -> Option<u32> {
        let hash = hash_of(run.color, run.letters);
        if let Some(&id) = self.index.get(&hash) {
            let picture = &mut self.pictures[id as usize];
            if picture.color == run.color && *picture.letters == *run.letters {
                picture.nodes += 1;
                return Some(id);
            }
        }
        let place = self.room_for(run.size, near, ahead)?;
        self.put_together(atlas, run, place);
        let picture = Picture {
            hash,
            color: run.color,
            letters: run.letters.into(),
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

    /// One node less shows a picture.
    pub(crate) fn leave(&mut self, picture: u32) {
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

    /// Points a node at a picture, and first at its page when `replace` says it shows another.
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

    /// Lets the compositor read what was written, and returns a page whose nodes have to leave it.
    pub(crate) fn finish(&mut self) -> Option<usize> {
        let mut leaving = std::mem::take(&mut self.leaving);
        for id in leaving.drain(..) {
            let picture = &mut self.pictures[id as usize];
            picture.leaving = false;
            if picture.nodes == 0 {
                self.gone.push(picture.place);
                self.forget(id);
            }
        }
        self.leaving = leaving;
        let closed = self.surplus();
        if let Some(page) = closed {
            self.close(page);
        }
        let gone: u64 = self.gone.iter().map(|place| taken(place.region)).sum();
        if self.waiting.is_empty() && gone * WORTH > self.open_texels() {
            std::mem::swap(&mut self.gone, &mut self.waiting);
            self.fenced = self.fence.as_mut().is_some_and(Fence::raise);
        }
        for page in self.pages.iter_mut().flatten() {
            page.unlock();
        }
        closed
    }

    fn forget(&mut self, id: u32) {
        let picture = &mut self.pictures[id as usize];
        picture.letters = Box::default();
        if self.index.get(&picture.hash) == Some(&id) {
            self.index.remove(&picture.hash);
        }
        self.vacant.push(id);
    }

    fn room_for(&mut self, size: [u32; 2], near: Option<usize>, ahead: u64) -> Option<Place> {
        for page in near.into_iter().chain(0..self.pages.len()) {
            if let Some(open) = &mut self.pages[page]
                && let Some(region) = open.allocate(size)
            {
                return Some(Place { page, region });
            }
        }
        let page = self.open(size, ahead)?;
        let region = self.pages[page].as_mut()?.allocate(size)?;
        Some(Place { page, region })
    }

    /// Opens a page with room for `ahead` texels, and in the first for what scrolling adds.
    fn open(&mut self, [width, height]: [u32; 2], ahead: u64) -> Option<usize> {
        let held: u64 = self.pages.iter().flatten().map(|page| page.held).sum();
        let wanted = match held {
            0 => ahead * 7 / 4,
            _ => ahead.max(held / 8) * 5 / 4,
        };
        let across = ACROSS.max((width + 2 * MARGIN).next_power_of_two());
        let rows = wanted.div_ceil(u64::from(across)) as u32;
        let rows = rows.min(MOST_ROWS).max(height) + 2 * MARGIN;
        let page = Page::new(across, rows.next_multiple_of(FEWEST_ROWS))?;
        let vacant = self.pages.iter().position(Option::is_none);
        let at = vacant.unwrap_or(self.pages.len());
        if at == self.pages.len() {
            self.pages.push(None);
        }
        self.pages[at] = Some(page);
        Some(at)
    }

    /// The emptiest page, when there is far more open than the runs take.
    fn surplus(&self) -> Option<usize> {
        let pages = || self.pages.iter().flatten();
        let open = self.open_texels();
        let held: u64 = pages().map(|page| page.held).sum();
        if open <= held * 3 + SPARE {
            return None;
        }
        let pages = self.pages.iter().enumerate();
        let pages = pages.filter_map(|(at, page)| Some((at, page.as_ref()?.held)));
        pages.min_by_key(|(_, held)| *held).map(|(at, _)| at)
    }

    /// RegionMoves the runs of a page to others and gives it up, unless one finds no room.
    fn close(&mut self, closing: usize) {
        let Some(page) = &mut self.pages[closing] else {
            return;
        };
        page.closing = page.lock();
        if !page.closing {
            return;
        }
        let mut ahead = page.held;
        for id in 0..self.pictures.len() {
            let Picture { place, nodes, .. } = self.pictures[id];
            if nodes == 0 || place.page != closing {
                continue;
            }
            let [_, _, width, height] = place.region.map(u32::from);
            let Some(next) = self.room_for([width, height], None, ahead) else {
                if let Some(page) = &mut self.pages[closing] {
                    page.closing = false;
                }
                return;
            };
            ahead = ahead.saturating_sub(taken(place.region));
            self.copy(place, next);
            self.pictures[id].place = next;
        }
        let elsewhere = |place: &Place| place.page != closing;
        self.gone.retain(elsewhere);
        self.waiting.retain(elsewhere);
        self.pages[closing] = None;
    }

    fn copy(&mut self, from: Place, to: Place) {
        let Ok([Some(old), Some(new)]) = self.pages.get_disjoint_mut([from.page, to.page]) else {
            return;
        };
        let [x, y, width, height] = from.region.map(usize::from);
        let [to_x, to_y, ..] = to.region.map(usize::from);
        new.wipe(to.region);
        for row in 0..height {
            let line = old.row([x, y + row], width);
            new.row([to_x, to_y + row], width).copy_from_slice(line);
        }
    }

    /// Lays the glyphs of a run one over the other, and puts them in its color in a region.
    fn put_together(&mut self, atlas: &Atlas, run: Spelling, place: Place) {
        let Some(page) = &mut self.pages[place.page] else {
            return;
        };
        let across = atlas.size().0 as usize;
        let [left, top, wide, tall] = place.region.map(usize::from);
        let Rgba([.., alpha]) = run.color;
        let opacities = &mut self.opacities;
        opacities.clear();
        opacities.resize(wide * tall, 0);
        for letter in run.letters {
            let [from_x, from_y, width, height] = letter.region.map(usize::from);
            let [x, y] = letter.at.map(usize::from);
            let (width, height) = (width.min(wide - x), height.min(tall - y));
            for row in 0..height {
                let coverage = &atlas.pixels()[(from_y + row) * across + from_x..][..width];
                cover(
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
            tint(&mut line[1..=wide], opacities, run.color);
        }
    }

    pub(crate) fn open_texels(&self) -> u64 {
        self.pages.iter().flatten().map(Page::texels).sum()
    }
}

/// Blue, green, red and alpha, premultiplied.
type Texel = [u8; 4];

/// A share of a value, both out of 255.
fn share(value: u8, of: u8) -> u8 {
    let product = u16::from(value) * u16::from(of) + 128;
    ((product + (product >> 8)) >> 8) as u8
}

/// Lays coverage of a color with some alpha over opacities.
fn cover(opacities: &mut [u8], coverage: &[u8], alpha: u8) {
    for (under, &coverage) in opacities.iter_mut().zip(coverage) {
        let over = share(coverage, alpha);
        *under = over + share(*under, 255 - over);
    }
}

/// Puts a color in texels, as opaque in each as it is told.
fn tint(texels: &mut [Texel], opacities: &[u8], Rgba([red, green, blue, _]): Rgba) {
    for (texel, &opacity) in texels.iter_mut().zip(opacities) {
        *texel = [
            share(blue, opacity),
            share(green, opacity),
            share(red, opacity),
            opacity,
        ];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgba = Rgba::rgb(255, 0, 0);
    /// Texels on a side of what the tests show, as tall as text is.
    const SIDE: u32 = 30;

    fn letter(atlas: &mut Atlas, size: u32) -> Letter {
        let region = atlas.allocate(size, size).expect("room in the atlas");
        atlas.write(region, &vec![255; (size * size) as usize]);
        Letter { region, at: [0, 0] }
    }

    fn pages() -> Pages {
        Pages::new(&CALayer::new())
    }

    fn run(color: Rgba, letters: &[Letter], size: [u32; 2]) -> Spelling<'_> {
        Spelling {
            color,
            letters,
            size,
        }
    }

    /// Shows runs of a color each, all of them the same square.
    fn fill(
        pages: &mut Pages,
        atlas: &Atlas,
        square: Letter,
        colors: std::ops::Range<u32>,
    ) -> Vec<u32> {
        let mut ahead = u64::from(colors.end - colors.start) * texels([SIDE; 2]);
        let shown = colors.map(|color| {
            let [red, green, ..] = color.to_le_bytes();
            let color = Rgba::rgb(red, green, 9);
            let picture = pages.take(atlas, run(color, &[square], [SIDE; 2]), None, ahead);
            ahead -= texels([SIDE; 2]);
            picture.expect("a surface")
        });
        shown.collect()
    }

    #[test]
    fn a_run_is_put_together_once_in_each_color() {
        let mut atlas = Atlas::new(64, 64);
        let a = letter(&mut atlas, 8);
        let b = Letter {
            at: [9, 0],
            ..letter(&mut atlas, 8)
        };
        let mut pages = pages();
        let mut take = |color, letters: &[Letter], size| {
            let run = run(color, letters, size);
            pages.take(&atlas, run, None, 0).expect("a surface")
        };

        let red = take(RED, &[a, b], [17, 8]);
        let blue = take(Rgba::rgb(0, 0, 255), &[a, b], [17, 8]);
        let alone = take(RED, &[a], [8, 8]);

        assert!(red != blue && red != alone && blue != alone);
        assert_eq!(take(RED, &[a, b], [17, 8]), red);
        assert_eq!(pages.open_texels(), u64::from(ACROSS * FEWEST_ROWS));
    }

    #[test]
    fn runs_that_leave_make_room_for_the_next_ones() {
        let mut atlas = Atlas::new(64, 64);
        let square = letter(&mut atlas, SIDE);
        let mut pages = pages();
        let mut shown = fill(&mut pages, &atlas, square, 0..64);
        pages.finish();
        let first = pages.open_texels();

        for round in 1..400 {
            pages.begin();
            for picture in shown.drain(..16) {
                pages.leave(picture);
            }
            let next = round * 100;
            shown.extend(fill(&mut pages, &atlas, square, next..next + 16));
            pages.finish();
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
        assert_eq!(pages.finish(), None);
        let next = fill(&mut pages, &atlas, square, 100..400);
        let page = pages.page_of(next[299]);
        assert_ne!(page, pages.page_of(screen[0]));

        for picture in &next[..299] {
            pages.leave(*picture);
        }
        assert_eq!(pages.finish(), None, "the compositor may still show them");
        for _ in 0..=PATIENCE {
            pages.begin();
        }

        assert_eq!(pages.finish(), Some(page));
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
        let found = pages.take(&atlas, run(RED, &[huge], [1500, 1500]), None, 0);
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
            letters.push(Letter { region, at });
        }
        let size = [49 * 15 + 16, 24];
        let mut pages = pages();
        for round in 0..6 {
            let started = std::time::Instant::now();
            for color in 0..400 {
                let color = Rgba::rgb(round, (color / 256) as u8, (color % 256) as u8);
                let picture = pages.take(&atlas, run(color, &letters, size), None, 0);
                pages.leave(picture.expect("a surface"));
            }
            let spent = started.elapsed();
            pages.finish();
            for _ in 0..=PATIENCE {
                pages.begin();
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
                cover(&mut opacities, &[*coverage; 20], alpha);
            }
            let mut texels = [Texel::default(); 20];
            tint(&mut texels, &opacities, Rgba([200, 0, 0, alpha]));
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
                assert_eq!(share(value, of), exact.round() as u8, "{value} of {of}");
            }
        }
    }
}
