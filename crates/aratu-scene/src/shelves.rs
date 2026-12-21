//! Rectangles placed in a box on shelves, one below the other, and given back.

/// Empty space left between neighbours, so linear sampling does not mix one with the other.
pub(crate) const GUTTER: u32 = 1;

/// A span of a shelf that its regions left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Hole {
    start: u32,
    end: u32,
}

/// Regions side by side, from the left, under a height the first of them set.
#[derive(Clone, Debug)]
struct Shelf {
    y: u32,
    height: u32,
    end: u32,
    holes: Vec<Hole>,
}

impl Shelf {
    fn new(y: u32, height: u32) -> Self {
        Self {
            y,
            height,
            end: 0,
            holes: Vec::new(),
        }
    }

    fn is_empty(&self) -> bool {
        self.end == 0
    }

    /// The narrowest hole a region this wide fits in.
    fn hole_for(&self, width: u32) -> Option<usize> {
        let spans = self.holes.iter().map(|hole| hole.end - hole.start);
        let fits = spans
            .enumerate()
            .filter(|(_, span)| *span >= width + GUTTER);
        fits.min_by_key(|(_, span)| *span).map(|(at, _)| at)
    }

    fn take(&mut self, width: u32) -> u32 {
        let Some(at) = self.hole_for(width) else {
            let x = self.end;
            self.end += width + GUTTER;
            return x;
        };
        let hole = &mut self.holes[at];
        let x = hole.start;
        hole.start += width + GUTTER;
        if hole.start == hole.end {
            self.holes.remove(at);
        }
        x
    }

    fn give_back(&mut self, mut hole: Hole) {
        let mut at = self.holes.partition_point(|other| other.start < hole.start);
        if let Some(next) = self.holes.get(at)
            && next.start == hole.end
        {
            hole.end = self.holes.remove(at).end;
        }
        if at > 0 && self.holes[at - 1].end == hole.start {
            at -= 1;
            hole.start = self.holes.remove(at).start;
        }
        match hole.end == self.end {
            true => self.end = hole.start,
            false => self.holes.insert(at, hole),
        }
    }
}

/// Places rectangles in a box on shelves, and takes them back.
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
            self.shelves.push(Shelf::new(self.next_y(), height));
        }
        if self.shelves[at].is_empty() {
            self.cut(at, height);
        }
        let shelf = &mut self.shelves[at];
        let x = shelf.take(width);
        Some([x, shelf.y, width, height].map(|side| side as u16))
    }

    /// Takes back a rectangle that `allocate` gave; empty shelves join, to be cut again.
    pub fn release(&mut self, region: [u16; 4]) {
        let [x, y, width, _] = region.map(u32::from);
        let found = self.shelves.binary_search_by_key(&y, |shelf| shelf.y);
        let mut at = found.expect("a region of these shelves");
        self.shelves[at].give_back(Hole {
            start: x,
            end: x + width + GUTTER,
        });
        if !self.shelves[at].is_empty() {
            return;
        }
        if self.shelves.get(at + 1).is_some_and(Shelf::is_empty) {
            self.join(at);
        }
        if at > 0 && self.shelves[at - 1].is_empty() {
            at -= 1;
            self.join(at);
        }
        if at + 1 == self.shelves.len() {
            self.shelves.pop();
        }
    }

    pub(crate) fn fits(&self, [width, height]: [u32; 2]) -> bool {
        self.shelf_for(width, height).is_some()
    }

    pub(crate) fn next_y(&self) -> u32 {
        match self.shelves.is_empty() {
            true => 0,
            false => self.used_height() + GUTTER,
        }
    }

    /// Makes the box this tall, with every region in its place.
    pub(crate) fn grow(&mut self, height: u32) {
        self.height = height;
    }

    /// Leaves an empty shelf with `height` rows, and the rest of its rows to another after it.
    fn cut(&mut self, at: usize, height: u32) {
        let Shelf { y, height: all, .. } = self.shelves[at];
        self.shelves[at].height = height;
        if all > height + GUTTER {
            let below = Shelf::new(y + height + GUTTER, all - height - GUTTER);
            self.shelves.insert(at + 1, below);
        }
    }

    /// Makes one empty shelf of two.
    fn join(&mut self, at: usize) {
        let next = self.shelves.remove(at + 1);
        self.shelves[at].height = next.y + next.height - self.shelves[at].y;
    }

    /// The lowest shelf in use tall enough, unless it is far too tall and there are rows to cut.
    fn shelf_for(&self, width: u32, height: u32) -> Option<usize> {
        if width == 0 || height == 0 || width > self.width {
            return None;
        }
        let fits = |shelf: &Shelf| {
            let room = shelf.end + width <= self.width || shelf.hole_for(width).is_some();
            shelf.height >= height && room
        };
        let lowest = |empty: bool| {
            let shelves = self.shelves.iter().enumerate();
            let fitting = shelves.filter(|(_, shelf)| shelf.is_empty() == empty && fits(shelf));
            fitting
                .min_by_key(|(_, shelf)| shelf.height)
                .map(|(at, _)| at)
        };
        let used = lowest(false);
        if used.is_some_and(|at| self.shelves[at].height <= height * 3 / 2 + 1) {
            return used;
        }
        let below = self.next_y() + height <= self.height;
        lowest(true)
            .or(below.then_some(self.shelves.len()))
            .or(used)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn a_region_given_back_makes_room_together_with_the_ones_beside_it() {
        let mut shelves = Shelves::new(64, 10);
        let at: Vec<_> = (0..6).filter_map(|_| shelves.allocate(9, 10)).collect();
        assert_eq!(shelves.allocate(9, 10), None, "the shelf is full");

        shelves.release(at[1]);
        shelves.release(at[3]);
        assert_eq!(shelves.allocate(19, 10), None, "ten free on either side");
        shelves.release(at[2]);
        assert_eq!(shelves.allocate(29, 10), Some([10, 0, 29, 10]));

        shelves.release(at[5]);
        shelves.release(at[4]);
        assert_eq!(shelves.allocate(24, 10), Some([40, 0, 24, 10]), "the end");
    }

    #[test]
    fn a_region_takes_the_narrowest_hole_it_fits_in() {
        let mut shelves = Shelves::new(64, 10);
        let wide = shelves.allocate(20, 10).expect("room");
        shelves.allocate(4, 10);
        let narrow = shelves.allocate(9, 10).expect("room");
        shelves.allocate(4, 10);
        shelves.release(wide);
        shelves.release(narrow);

        assert_eq!(shelves.allocate(8, 10), Some([narrow[0], 0, 8, 10]));
        assert_eq!(shelves.allocate(12, 10), Some([0, 0, 12, 10]));
        assert_eq!(
            shelves.allocate(7, 10),
            Some([13, 0, 7, 10]),
            "what was left"
        );
    }

    #[test]
    fn empty_shelves_join_and_are_cut_to_the_next_heights() {
        let mut shelves = Shelves::new(32, 40);
        let at = [9, 9, 9].map(|height| shelves.allocate(30, height).expect("room"));
        let last = shelves.allocate(30, 10).expect("room");
        assert_eq!(shelves.allocate(30, 12), None);

        shelves.release(at[0]);
        shelves.release(at[1]);
        assert_eq!(shelves.allocate(30, 12), Some([0, 0, 30, 12]));
        assert_eq!(shelves.allocate(30, 6), Some([0, 13, 30, 6]), "the rest");

        shelves.release(last);
        shelves.release(at[2]);
        assert_eq!(shelves.used_height(), 19, "nothing is kept past the last");
    }

    #[test]
    fn regions_never_touch_whatever_comes_and_goes() {
        let (across, down) = (256_u32, 256_u32);
        let mut shelves = Shelves::new(across, down);
        let mut owner = vec![0_u32; (across * down) as usize];
        let mut held: Vec<([u16; 4], u32)> = Vec::new();
        let mut seed = 11_u32;
        let mut next = |below: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % below
        };
        let mut placed = 0_u64;
        for name in 1..=30_000_u32 {
            let size = [3 + next(50), 8 + next(20)];
            let Some(at) = shelves.allocate(size[0], size[1]) else {
                let (gone, name) = held.swap_remove(next(held.len() as u32) as usize);
                let [x, y, width, height] = gone.map(u32::from);
                for texel in (y..y + height).flat_map(|row| {
                    let first = (row * across + x) as usize;
                    first..first + width as usize
                }) {
                    assert_eq!(owner[texel], name, "written by another region");
                    owner[texel] = 0;
                }
                shelves.release(gone);
                continue;
            };
            let [x, y, width, height] = at.map(u32::from);
            assert!(x + width <= across && y + height <= down, "{at:?}");
            for row in y.saturating_sub(1)..(y + height + 1).min(down) {
                for column in x.saturating_sub(1)..(x + width + 1).min(across) {
                    let texel = &mut owner[(row * across + column) as usize];
                    assert_eq!(*texel, 0, "{at:?} touches another region");
                    let inside = (x..x + width).contains(&column) && (y..y + height).contains(&row);
                    if inside {
                        *texel = name;
                    }
                }
            }
            held.push((at, name));
            placed += 1;
        }
        assert!(placed > 14_000, "{placed} placed");

        for (at, _) in held {
            shelves.release(at);
        }
        assert_eq!(shelves.used_height(), 0);
        assert!(shelves.shelves.is_empty());
    }
}
