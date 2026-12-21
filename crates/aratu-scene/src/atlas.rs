use std::cmp::Reverse;

/// Empty space left between neighbours, so linear sampling does not mix one with the other.
const GUTTER: u32 = 1;
/// Sides of the first atlas with something in it.
const SMALLEST: [u32; 2] = [1024, 256];
/// Texels under which the atlas only grows: a few screens of small text on a dense display.
const FLOOR: u64 = 1024 * 2048;
/// Region of the atlas, in texels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Regions side by side, from the left, under a height the first of them set.
#[derive(Clone, Copy, Debug)]
struct Shelf {
    y: u32,
    height: u32,
    end: u32,
}

/// Places rectangles in a box on shelves, one below the other.
#[derive(Debug, Default)]
pub struct Shelves {
    width: u32,
    height: u32,
    shelves: Vec<Shelf>,
}

impl Shelves {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            shelves: Vec::new(),
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// How many rows, from the top, belong to some shelf.
    pub fn used_height(&self) -> u32 {
        self.shelves.last().map_or(0, |last| last.y + last.height)
    }

    /// Reserves a rectangle on the shelf that wastes the least; `None` if it does not fit.
    pub fn allocate(&mut self, width: u32, height: u32) -> Option<[u16; 4]> {
        let at = self.shelf_for(width, height)?;
        if at == self.shelves.len() {
            self.shelves.push(Shelf {
                y: self.next_y(),
                height,
                end: 0,
            });
        }
        let shelf = &mut self.shelves[at];
        let x = shelf.end;
        shelf.end += width + GUTTER;
        Some([x, shelf.y, width, height].map(|side| side as u16))
    }

    fn fits(&self, [width, height]: [u32; 2]) -> bool {
        self.shelf_for(width, height).is_some()
    }

    fn next_y(&self) -> u32 {
        match self.shelves.is_empty() {
            true => 0,
            false => self.used_height() + GUTTER,
        }
    }

    /// The lowest shelf tall enough, unless it is far too tall and a new one, past the last, fits.
    fn shelf_for(&self, width: u32, height: u32) -> Option<usize> {
        if width == 0 || height == 0 || width > self.width {
            return None;
        }
        let another = self.next_y() + height <= self.height;
        self.shelves
            .iter()
            .enumerate()
            .filter(|(_, shelf)| shelf.height >= height && shelf.end + width <= self.width)
            .min_by_key(|(_, shelf)| shelf.height)
            .filter(|(_, shelf)| !another || shelf.height <= height * 3 / 2 + 1)
            .map(|(at, _)| at)
            .or(another.then_some(self.shelves.len()))
    }
}

/// Where each region still in use went when the atlas was packed, by where it was.
#[derive(Debug)]
pub struct Moves(Vec<[[u16; 4]; 2]>);

impl Moves {
    /// The new place of a region; `None` for one that was not in use, which is gone.
    pub fn get(&self, region: [u16; 4]) -> Option<[u16; 4]> {
        let at = self.0.binary_search_by_key(&region, |[from, _]| *from);
        at.ok().map(|at| self.0[at][1])
    }
}

/// How the atlas made room: larger with every region in its place, or packed anew.
#[derive(Debug)]
pub enum Room {
    Grown,
    Packed(Moves),
}

/// Glyph coverage, one byte per texel, and the rectangle that changed since the last upload.
#[derive(Default)]
pub struct Atlas {
    shelves: Shelves,
    pixels: Vec<u8>,
    dirty: Option<AtlasRegion>,
    generation: u32,
}

impl Atlas {
    /// The most either side grows to: every GPU takes a texture this large.
    pub const LARGEST: u32 = 4096;

    pub fn new(width: u32, height: u32) -> Self {
        Self {
            shelves: Shelves::new(width, height),
            pixels: vec![0; (width * height) as usize],
            ..Self::default()
        }
    }

    pub fn size(&self) -> (u32, u32) {
        self.shelves.size()
    }

    /// Changes when the regions move: a copy made under another generation is of no use.
    pub fn generation(&self) -> u32 {
        self.generation
    }

    pub fn is_empty(&self) -> bool {
        self.pixels.is_empty()
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty.is_some()
    }

    /// Reserves a rectangle; `None` if it does not fit until something makes room.
    pub fn allocate(&mut self, width: u32, height: u32) -> Option<[u16; 4]> {
        self.shelves.allocate(width, height)
    }

    /// Copies `coverage`, row by row, into the reserved rectangle.
    pub fn write(&mut self, at: [u16; 4], coverage: &[u8]) {
        let [x, y, width, height] = at.map(u32::from);
        assert_eq!(
            coverage.len(),
            (width * height) as usize,
            "coverage does not match the region"
        );
        let (across, down) = self.size();
        assert!(
            x + width <= across && y + height <= down,
            "region outside the atlas"
        );
        for row in 0..height {
            let from = (row * width) as usize;
            let to = ((y + row) * across + x) as usize;
            self.pixels[to..to + width as usize]
                .copy_from_slice(&coverage[from..from + width as usize]);
        }
        self.mark(AtlasRegion {
            x,
            y,
            width,
            height,
        });
    }

    /// How many rows, from the top, already have some rectangle reserved.
    pub fn used_height(&self) -> u32 {
        self.shelves.used_height()
    }

    pub fn take_dirty(&mut self) -> Option<AtlasRegion> {
        self.dirty.take()
    }

    /// Marks for upload everything already reserved; the rest of the atlas is still zero.
    pub fn invalidate(&mut self) {
        let used = self.used_height();
        if used > 0 {
            self.dirty = Some(AtlasRegion {
                x: 0,
                y: 0,
                width: self.size().0,
                height: used,
            });
        }
    }

    /// Makes room for a region of `need` with no region moved, as long as the atlas is small.
    pub(crate) fn grow_for(&mut self, need: [u32; 2]) -> bool {
        let [wide, tall] = need;
        if wide.max(tall) > Self::LARGEST {
            return false;
        }
        if self.is_empty() {
            let [width, height] = [0, 1].map(|at| SMALLEST[at].max(need[at].next_power_of_two()));
            *self = Self {
                generation: self.generation,
                ..Self::new(width, height)
            };
            return true;
        }
        let (width, height) = self.size();
        let below = self.shelves.next_y() + tall;
        let taller = (2 * height).max(below.next_power_of_two());
        let small = u64::from(width) * u64::from(height) < FLOOR;
        let grows = small && wide <= width && taller <= Self::LARGEST;
        if grows {
            self.grow(taller);
        }
        grows
    }

    /// Makes room for a region of `need`, dropping what is not in `used` unless a quarter is.
    pub(crate) fn make_room(&mut self, need: [u32; 2], used: &[[u16; 4]]) -> Option<Room> {
        if need.iter().any(|side| *side > Self::LARGEST) {
            return None;
        }
        let regions = used.iter().map(|[_, _, width, height]| [*width, *height]);
        let held: u64 = regions.map(|size| texels(size.map(u32::from))).sum();
        let wanted = FLOOR.max(4 * (held + texels(need)));
        let mut sides = [0, 1].map(|at| SMALLEST[at].max(need[at].next_power_of_two()));
        while u64::from(sides[0]) * u64::from(sides[1]) < wanted {
            let Some(next) = larger(sides) else { break };
            sides = next;
        }
        let (across, down) = self.size();
        let below = self.shelves.next_y() + need[1];
        loop {
            let [width, height] = sides;
            if width == across && height > down && below <= height {
                self.grow(height);
                return Some(Room::Grown);
            }
            if let Some(moves) = self.pack(sides, need, used) {
                return Some(Room::Packed(moves));
            }
            sides = larger(sides)?;
        }
    }

    fn grow(&mut self, height: u32) {
        let (width, _) = self.size();
        let used = (width * self.used_height()) as usize;
        let mut pixels = vec![0; (width * height) as usize];
        pixels[..used].copy_from_slice(&self.pixels[..used]);
        self.pixels = pixels;
        self.shelves.height = height;
    }

    /// Moves `used` into an atlas of these sides, tallest first; `None` if `need` has no room left.
    fn pack(&mut self, sides: [u32; 2], need: [u32; 2], used: &[[u16; 4]]) -> Option<Moves> {
        let [width, height] = sides;
        let mut shelves = Shelves::new(width, height);
        let mut tallest_first = used.to_vec();
        tallest_first.sort_unstable_by_key(|[_, _, width, height]| Reverse((*height, *width)));
        let mut moves = Vec::with_capacity(used.len());
        for from in tallest_first {
            let to = shelves.allocate(u32::from(from[2]), u32::from(from[3]))?;
            moves.push([from, to]);
        }
        if !shelves.fits(need) {
            return None;
        }
        let (across, _) = self.size();
        let mut pixels = vec![0; (width * height) as usize];
        for [from, to] in &moves {
            let [x, y, wide, tall] = from.map(usize::from);
            let [to_x, to_y, ..] = to.map(usize::from);
            for row in 0..tall {
                let from = (y + row) * across as usize + x;
                let to = (to_y + row) * width as usize + to_x;
                pixels[to..to + wide].copy_from_slice(&self.pixels[from..from + wide]);
            }
        }
        moves.sort_unstable();
        self.shelves = shelves;
        self.pixels = pixels;
        self.generation = self.generation.wrapping_add(1);
        self.dirty = None;
        self.invalidate();
        Some(Moves(moves))
    }

    fn mark(&mut self, region: AtlasRegion) {
        self.dirty = Some(match self.dirty {
            None => region,
            Some(old) => {
                let x = old.x.min(region.x);
                let y = old.y.min(region.y);
                let right = (old.x + old.width).max(region.x + region.width);
                let bottom = (old.y + old.height).max(region.y + region.height);
                AtlasRegion {
                    x,
                    y,
                    width: right - x,
                    height: bottom - y,
                }
            }
        });
    }
}

/// What a region takes up with the space around it.
fn texels([width, height]: [u32; 2]) -> u64 {
    u64::from(width + GUTTER) * u64::from(height + GUTTER)
}

/// Twice as tall, or twice as wide once it is as tall as it gets.
fn larger([width, height]: [u32; 2]) -> Option<[u32; 2]> {
    match (width < Atlas::LARGEST, height < Atlas::LARGEST) {
        (_, true) => Some([width, height * 2]),
        (true, false) => Some([width * 2, height]),
        (false, false) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_fill_a_shelf_then_start_the_next_one() {
        let mut atlas = Atlas::new(16, 16);

        assert_eq!(atlas.allocate(6, 5), Some([0, 0, 6, 5]));
        assert_eq!(atlas.allocate(6, 4), Some([7, 0, 6, 4]));
        assert_eq!(atlas.allocate(6, 5), Some([0, 6, 6, 5]), "a new shelf");
        assert_eq!(atlas.allocate(6, 6), None, "no room below");
        assert_eq!(atlas.allocate(17, 1), None, "wider than the atlas");
    }

    #[test]
    fn a_region_goes_on_the_shelf_that_wastes_the_least() {
        let mut shelves = Shelves::new(64, 64);
        shelves.allocate(8, 20);
        shelves.allocate(8, 12);

        assert_eq!(shelves.allocate(8, 11), Some([9, 21, 8, 11]));
        assert_eq!(shelves.allocate(8, 15), Some([9, 0, 8, 15]));
        assert_eq!(
            shelves.allocate(8, 4),
            Some([0, 34, 8, 4]),
            "a shelf of its own"
        );
        assert_eq!(shelves.used_height(), 38);
    }

    #[test]
    fn a_short_region_takes_a_tall_shelf_when_nothing_fits_below() {
        let mut shelves = Shelves::new(64, 22);
        shelves.allocate(8, 20);

        assert_eq!(shelves.allocate(8, 3), Some([9, 0, 8, 3]));
    }

    fn filled(atlas: &mut Atlas, width: u32, height: u32, value: u8) -> [u16; 4] {
        let at = atlas.allocate(width, height).expect("room for the region");
        atlas.write(at, &vec![value; (width * height) as usize]);
        at
    }

    fn holds(atlas: &Atlas, at: [u16; 4], value: u8) -> bool {
        let [x, y, width, height] = at.map(usize::from);
        let across = atlas.size().0 as usize;
        (y..y + height).all(|row| {
            atlas.pixels()[row * across + x..][..width]
                .iter()
                .all(|texel| *texel == value)
        })
    }

    #[test]
    fn a_large_atlas_grows_in_place_with_a_quarter_of_it_in_use() {
        let mut atlas = Atlas::new(1024, 2048);
        let used: Vec<[u16; 4]> = (0..5)
            .map(|at| filled(&mut atlas, 255, 500, at + 1))
            .collect();
        let generation = atlas.generation();

        let room = atlas.make_room([255, 500], &used);

        assert!(matches!(room, Some(Room::Grown)), "{room:?}");
        assert_eq!(atlas.size(), (1024, 4096));
        assert_eq!(atlas.generation(), generation, "no region moved");
        for (at, value) in used.iter().zip(1..) {
            assert!(holds(&atlas, *at, value));
        }
        assert!(atlas.allocate(255, 500).is_some());
    }

    #[test]
    fn a_small_atlas_grows_without_asking_what_is_in_use() {
        let mut atlas = Atlas::new(1024, 256);
        let early = filled(&mut atlas, 1000, 250, 9);

        assert!(atlas.grow_for([1000, 200]));
        assert_eq!(atlas.size(), (1024, 512));
        assert!(atlas.grow_for([1000, 1100]), "as tall as the region needs");
        assert_eq!(atlas.size(), (1024, 2048));

        assert!(holds(&atlas, early, 9));
        assert!(!atlas.grow_for([1000, 200]), "no longer small");
        let room = atlas.make_room([1000, 200], &[]);
        assert!(matches!(room, Some(Room::Packed(_))), "{room:?}");
        assert_eq!(atlas.used_height(), 0, "nothing was in use");
    }

    #[test]
    fn packing_keeps_the_regions_in_use_and_drops_the_others() {
        let mut atlas = Atlas::new(1024, 2048);
        let regions: Vec<[u16; 4]> = (0..20)
            .map(|at| filled(&mut atlas, 200, 60 - at, at as u8 + 1))
            .collect();
        let used = [regions[3], regions[17]];
        let generation = atlas.generation();

        let Some(Room::Packed(moves)) = atlas.make_room([100, 100], &used) else {
            panic!("two regions in twenty were in use");
        };

        assert_eq!(atlas.size(), (1024, 2048));
        assert_ne!(atlas.generation(), generation);
        assert_eq!(moves.get(regions[4]), None);
        for (from, value) in used.iter().zip([4, 18]) {
            let to = moves.get(*from).expect("a region in use");
            assert_eq!(to[2..], from[2..]);
            assert!(holds(&atlas, to, value));
        }
        assert_eq!(atlas.used_height(), 57, "one shelf as tall as the taller");
        assert!(atlas.allocate(100, 100).is_some());
        assert!(atlas.is_dirty(), "every copy needs the new places");
    }

    #[test]
    fn an_empty_atlas_starts_small_and_as_large_as_the_first_region_needs() {
        let mut atlas = Atlas::default();
        assert!(atlas.grow_for([10, 10]));
        assert_eq!(atlas.size(), (1024, 256));

        let mut atlas = Atlas::default();
        assert!(atlas.grow_for([1500, 900]));
        assert_eq!(atlas.size(), (2048, 1024));
        assert!(atlas.allocate(1500, 900).is_some());
    }

    #[test]
    fn a_region_wider_than_a_small_atlas_packs_it_wider() {
        let mut atlas = Atlas::new(1024, 256);
        let used = filled(&mut atlas, 40, 40, 7);
        assert!(!atlas.grow_for([1500, 40]));

        let Some(Room::Packed(moves)) = atlas.make_room([1500, 40], &[used]) else {
            panic!("the width cannot grow in place");
        };

        assert!(atlas.allocate(1500, 40).is_some());
        let at = moves.get(used).expect("still in use");
        assert!(holds(&atlas, at, 7));
    }

    #[test]
    fn a_region_larger_than_any_atlas_finds_no_room() {
        let mut atlas = Atlas::default();
        assert!(!atlas.grow_for([4097, 10]));
        assert!(atlas.make_room([4097, 10], &[]).is_none());
        assert!(atlas.is_empty());
    }

    #[test]
    fn a_full_atlas_of_the_largest_size_finds_no_room() {
        let mut atlas = Atlas::new(4096, 4096);
        let used: Vec<[u16; 4]> = (0..16)
            .map(|_| atlas.allocate(1023, 1023).expect("sixteen fit"))
            .collect();

        assert!(atlas.make_room([1023, 1023], &used).is_none());
        assert!(matches!(
            atlas.make_room([1023, 1023], &used[1..]),
            Some(Room::Packed(_))
        ));
    }

    #[test]
    fn regions_in_use_keep_their_texels_through_any_number_of_rounds() {
        let mut atlas = Atlas::default();
        let mut used: Vec<([u16; 4], u8)> = Vec::new();
        let mut seed = 7_u32;
        let mut next = |below: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % below
        };
        let mut packed = 0;
        for round in 0..20_000_u32 {
            let size = [4 + next(60), 4 + next(60)];
            let value = (round % 255) as u8 + 1;
            while !atlas.shelves.fits(size) {
                if atlas.grow_for(size) {
                    continue;
                }
                let regions: Vec<[u16; 4]> = used.iter().map(|(at, _)| *at).collect();
                let room = atlas.make_room(size, &regions).expect("room for a glyph");
                if let Room::Packed(moves) = room {
                    packed += 1;
                    for (at, _) in &mut used {
                        *at = moves.get(*at).expect("a region in use");
                    }
                }
            }
            used.push((filled(&mut atlas, size[0], size[1], value), value));
            if used.len() > 400 {
                used.swap_remove(next(400) as usize);
            }
        }

        assert!(packed > 10, "packed {packed} times");
        let (width, height) = atlas.size();
        assert_eq!((width, height), (1024, 2048));
        for (at, value) in &used {
            assert!(holds(&atlas, *at, *value), "{at:?}");
        }
    }

    #[test]
    fn writes_land_in_their_region_and_grow_the_dirty_rectangle() {
        let mut atlas = Atlas::new(8, 8);
        assert!(!atlas.is_dirty());

        let first = atlas.allocate(2, 2).unwrap();
        atlas.write(first, &[1, 2, 3, 4]);
        let second = atlas.allocate(3, 1).unwrap();
        atlas.write(second, &[9, 9, 9]);

        assert_eq!(&atlas.pixels()[0..6], &[1, 2, 0, 9, 9, 9]);
        assert_eq!(&atlas.pixels()[8..10], &[3, 4]);
        let dirty = AtlasRegion {
            x: 0,
            y: 0,
            width: 6,
            height: 2,
        };
        assert_eq!(atlas.take_dirty(), Some(dirty));
        assert_eq!(atlas.take_dirty(), None);
    }

    #[test]
    fn invalidating_resends_only_the_shelves_in_use() {
        let mut atlas = Atlas::new(64, 64);
        atlas.invalidate();
        assert!(!atlas.is_dirty(), "nothing was allocated yet");

        let region = atlas.allocate(4, 6).unwrap();
        atlas.write(region, &[255; 24]);
        atlas.take_dirty();
        atlas.invalidate();

        let used = AtlasRegion {
            x: 0,
            y: 0,
            width: 64,
            height: 6,
        };
        assert_eq!(atlas.take_dirty(), Some(used));
    }

    #[test]
    fn an_empty_atlas_has_nothing_to_send() {
        let mut atlas = Atlas::default();
        atlas.invalidate();
        assert!(atlas.is_empty());
        assert_eq!(atlas.take_dirty(), None);
        assert_eq!(atlas.allocate(1, 1), None);
    }
}
