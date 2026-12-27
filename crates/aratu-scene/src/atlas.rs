use crate::shelves::{GUTTER, Shelves};
use crate::{AtlasTexels, TexelRegion};

const INITIAL_SIZE: [u32; 2] = [1024, 256];
// A few screens of small text on a dense display: below this the atlas only grows.
const PACK_THRESHOLD: u64 = 1024 * 2048;

pub(crate) fn region_key([x, y, width, height]: [u16; 4]) -> u64 {
    let size = u64::from(height) << 16 | u64::from(width);
    size << 32 | u64::from(x) << 16 | u64::from(y)
}

fn numbered(region: u64) -> [u16; 4] {
    [16, 0, 32, 48].map(|bits| (region >> bits) as u16)
}

// Regions, from the tallest to the lowest, and where each of them goes.
type Places = Vec<(u64, [u16; 4])>;

/// Where each region moved when the atlas was packed.
#[derive(Debug)]
pub struct RegionMoves(Places);

impl RegionMoves {
    /// Returns the new place of a region, or `None` if it was dropped.
    pub fn get(&self, region: [u16; 4]) -> Option<[u16; 4]> {
        let at = self
            .0
            .binary_search_by_key(&region_key(region), |(from, _)| *from);
        at.ok().map(|at| self.0[at].1)
    }
}

/// How the atlas made room: by growing, or by packing the regions still in use.
#[derive(Debug)]
pub enum AtlasChange {
    Grown,
    Packed(RegionMoves),
}

/// Glyph coverage, one byte per texel, and the area that changed since the last upload.
#[derive(Default)]
pub struct Atlas {
    shelves: Shelves,
    texels: AtlasTexels,
    dirty: Option<TexelRegion>,
    generation: u32,
}

impl Atlas {
    /// The largest side of the atlas, which every GPU accepts as a texture.
    pub const LARGEST: u32 = 4096;

    pub fn new(width: u32, height: u32) -> Self {
        Self {
            shelves: Shelves::new(width, height),
            texels: AtlasTexels::new(width),
            ..Self::default()
        }
    }

    pub fn size(&self) -> (u32, u32) {
        self.shelves.size()
    }

    /// Changes when regions move, which makes copies of the atlas stale.
    pub fn generation(&self) -> u32 {
        self.generation
    }

    pub fn is_empty(&self) -> bool {
        self.size() == (0, 0)
    }

    pub fn texels(&self) -> &AtlasTexels {
        &self.texels
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty.is_some()
    }

    /// Reserves a region; `None` when it does not fit.
    pub fn allocate(&mut self, width: u32, height: u32) -> Option<[u16; 4]> {
        self.shelves.allocate(width, height)
    }

    /// Copies `coverage`, row by row, into a reserved region.
    pub fn write(&mut self, at: [u16; 4], coverage: &[u8]) {
        let region = TexelRegion::from(at);
        let TexelRegion {
            x,
            y,
            width,
            height,
        } = region;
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
        for (y, row) in (y..y + height).zip(coverage.chunks_exact(width.max(1) as usize)) {
            self.texels.row_mut([x, y], width).copy_from_slice(row);
        }
        self.mark(region);
    }

    /// Returns how many rows, from the top, have a reserved region.
    pub fn used_height(&self) -> u32 {
        self.shelves.used_height()
    }

    pub fn take_dirty(&mut self) -> Option<TexelRegion> {
        self.dirty.take()
    }

    /// Marks every reserved region for upload.
    pub fn invalidate(&mut self) {
        let used = self.used_height();
        if used > 0 {
            self.dirty = Some(TexelRegion {
                x: 0,
                y: 0,
                width: self.size().0,
                height: used,
            });
        }
    }

    pub(crate) fn grow_for(&mut self, need: [u32; 2]) -> bool {
        let [wide, tall] = need;
        if wide.max(tall) > Self::LARGEST {
            return false;
        }
        if self.is_empty() {
            let [width, height] =
                [0, 1].map(|at| INITIAL_SIZE[at].max(need[at].next_power_of_two()));
            *self = Self {
                generation: self.generation,
                ..Self::new(width, height)
            };
            return true;
        }
        let (width, height) = self.size();
        let below = self.shelves.next_y() + tall;
        let taller = (2 * height).max(below.next_power_of_two());
        let small = u64::from(width) * u64::from(height) < PACK_THRESHOLD;
        let grows = small && wide <= width && taller <= Self::LARGEST;
        if grows {
            self.shelves.set_height(taller);
        }
        grows
    }

    pub(crate) fn make_room(&mut self, need: [u32; 2], used: &[u64]) -> Option<AtlasChange> {
        if need.iter().any(|side| *side > Self::LARGEST) {
            return None;
        }
        let held = |region: &u64| {
            let [_, _, width, height] = numbered(*region).map(u32::from);
            padded_area([width, height])
        };
        let held: u64 = used.iter().map(held).sum();
        let wanted = PACK_THRESHOLD.max(4 * (held + padded_area(need)));
        let mut sides = [0, 1].map(|at| INITIAL_SIZE[at].max(need[at].next_power_of_two()));
        while u64::from(sides[0]) * u64::from(sides[1]) < wanted {
            let Some(next) = doubled(sides) else { break };
            sides = next;
        }
        let (across, down) = self.size();
        let below = self.shelves.next_y() + need[1];
        loop {
            let [width, height] = sides;
            if width == across && height > down && below <= height {
                self.shelves.set_height(height);
                return Some(AtlasChange::Grown);
            }
            if let Some(moves) = self.pack(sides, need, used) {
                return Some(AtlasChange::Packed(moves));
            }
            sides = doubled(sides)?;
        }
    }

    fn pack(&mut self, sides: [u32; 2], need: [u32; 2], used: &[u64]) -> Option<RegionMoves> {
        let beside = placed(sides, used).filter(|(shelves, _)| shelves.fits(need));
        let (shelves, mut moves) = beside.or_else(|| placed_around(need, sides, used))?;
        let mut texels = AtlasTexels::new(sides[0]);
        for (from, to) in &moves {
            let [x, y, wide, _] = to.map(u32::from);
            for (y, row) in (y..).zip(self.texels.rows(numbered(*from).into())) {
                texels.row_mut([x, y], wide).copy_from_slice(row);
            }
        }
        moves.reverse();
        self.shelves = shelves;
        self.texels = texels;
        self.generation = self.generation.wrapping_add(1);
        self.dirty = None;
        self.invalidate();
        Some(RegionMoves(moves))
    }

    /// Marks a region for upload.
    pub fn mark(&mut self, region: TexelRegion) {
        self.dirty = Some(match self.dirty {
            None => region,
            Some(old) => {
                let x = old.x.min(region.x);
                let y = old.y.min(region.y);
                let right = (old.x + old.width).max(region.x + region.width);
                let bottom = (old.y + old.height).max(region.y + region.height);
                TexelRegion {
                    x,
                    y,
                    width: right - x,
                    height: bottom - y,
                }
            }
        });
    }
}

fn placed([width, height]: [u32; 2], regions: &[u64]) -> Option<(Shelves, Places)> {
    let mut shelves = Shelves::new(width, height);
    let places = regions.iter().rev().map(|region| {
        let [_, _, wide, tall] = numbered(*region).map(u32::from);
        Some((*region, shelves.allocate(wide, tall)?))
    });
    let places = places.collect::<Option<Places>>()?;
    Some((shelves, places))
}

// A region that is taller than most in use may only fit if it has its shelf before them.
fn placed_around(need: [u32; 2], sides: [u32; 2], used: &[u64]) -> Option<(Shelves, Places)> {
    let needed = region_key([0, 0, need[0] as u16, need[1] as u16]);
    let shorter = used.partition_point(|region| *region < needed);
    let mut all = used.to_vec();
    all.insert(shorter, needed);
    let (mut shelves, mut places) = placed(sides, &all)?;
    let (_, room) = places.remove(used.len() - shorter);
    shelves.release(room);
    Some((shelves, places))
}

fn padded_area([width, height]: [u32; 2]) -> u64 {
    u64::from(width + GUTTER) * u64::from(height + GUTTER)
}

fn doubled([width, height]: [u32; 2]) -> Option<[u32; 2]> {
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

    fn filled(atlas: &mut Atlas, width: u32, height: u32, value: u8) -> [u16; 4] {
        let at = atlas.allocate(width, height).expect("room for the region");
        atlas.write(at, &vec![value; (width * height) as usize]);
        at
    }

    fn in_order(regions: &[[u16; 4]]) -> Vec<u64> {
        let mut numbers: Vec<u64> = regions.iter().copied().map(region_key).collect();
        numbers.sort_unstable();
        numbers
    }

    #[test]
    fn the_number_of_a_region_tells_it_back_and_grows_with_its_height() {
        let tall = [4095, 7, 3, 300];
        let wide = [1, 4095, 4096, 299];
        for region in [tall, wide, [0; 4], [u16::MAX; 4]] {
            assert_eq!(numbered(region_key(region)), region);
        }
        assert!(region_key(tall) > region_key(wide));
        assert!(region_key(wide) > region_key([4095, 4095, 4095, 299]));
    }

    fn holds(atlas: &Atlas, at: [u16; 4], value: u8) -> bool {
        let mut texels = atlas.texels().rows(at.into()).flatten();
        texels.all(|texel| *texel == value)
    }

    #[test]
    fn a_large_atlas_grows_in_place_with_a_quarter_of_it_in_use() {
        let mut atlas = Atlas::new(1024, 2048);
        let used: Vec<[u16; 4]> = (0..5)
            .map(|at| filled(&mut atlas, 255, 500, at + 1))
            .collect();
        let generation = atlas.generation();

        let room = atlas.make_room([255, 500], &in_order(&used));

        assert!(matches!(room, Some(AtlasChange::Grown)), "{room:?}");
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
        assert!(matches!(room, Some(AtlasChange::Packed(_))), "{room:?}");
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

        let Some(AtlasChange::Packed(moves)) = atlas.make_room([100, 100], &in_order(&used)) else {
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

        let Some(AtlasChange::Packed(moves)) = atlas.make_room([1500, 40], &[region_key(used)])
        else {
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
    fn a_region_taller_than_all_in_use_finds_room_beside_them() {
        let mut atlas = Atlas::new(1024, 4096);
        let used = [
            filled(&mut atlas, 120, 790, 1),
            filled(&mut atlas, 240, 1620, 2),
        ];
        let room = atlas.make_room([304, 2048], &in_order(&used));
        let Some(AtlasChange::Packed(moves)) = room else {
            panic!("most of the atlas is empty: {room:?}");
        };
        assert!(atlas.allocate(304, 2048).is_some());
        for (from, value) in used.iter().zip(1..) {
            let to = moves.get(*from).expect("it is in use");
            assert!(holds(&atlas, to, value));
        }
    }

    #[test]
    fn a_full_atlas_of_the_largest_size_finds_no_room() {
        let mut atlas = Atlas::new(4096, 4096);
        let used: Vec<[u16; 4]> = (0..16)
            .map(|_| atlas.allocate(1023, 1023).expect("sixteen fit"))
            .collect();

        assert!(atlas.make_room([1023, 1023], &in_order(&used)).is_none());
        assert!(matches!(
            atlas.make_room([1023, 1023], &in_order(&used[1..])),
            Some(AtlasChange::Packed(_))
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
                let room = atlas.make_room(size, &in_order(&regions));
                let room = room.expect("room for a glyph");
                if let AtlasChange::Packed(moves) = room {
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

        assert_eq!(atlas.texels().row([0, 0], 6), [1, 2, 0, 9, 9, 9]);
        assert_eq!(atlas.texels().row([0, 1], 2), [3, 4]);
        let dirty = TexelRegion {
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

        let used = TexelRegion {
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
