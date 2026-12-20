/// Empty space left between neighbours, so linear sampling does not mix one with the other.
const GUTTER: u32 = 1;

/// Region of the atlas, in texels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Glyph coverage, one byte per texel, and the rectangle that changed since the last upload.
#[derive(Default)]
pub struct Atlas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    dirty: Option<AtlasRegion>,
    shelf_x: u32,
    shelf_y: u32,
    shelf_height: u32,
}

impl Atlas {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; (width * height) as usize],
            ..Self::default()
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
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

    /// Reserves a rectangle on shelves, from left to right; `None` if it does not fit.
    pub fn allocate(&mut self, width: u32, height: u32) -> Option<[u16; 4]> {
        if width == 0 || height == 0 || width > self.width {
            return None;
        }
        if self.shelf_x + width > self.width {
            self.shelf_y += self.shelf_height + GUTTER;
            self.shelf_x = 0;
            self.shelf_height = 0;
        }
        if self.shelf_y + height > self.height {
            return None;
        }
        let at = [
            self.shelf_x as u16,
            self.shelf_y as u16,
            width as u16,
            height as u16,
        ];
        self.shelf_x += width + GUTTER;
        self.shelf_height = self.shelf_height.max(height);
        Some(at)
    }

    /// Copies `coverage`, row by row, into the reserved rectangle.
    pub fn write(&mut self, at: [u16; 4], coverage: &[u8]) {
        let [x, y, width, height] = at.map(u32::from);
        assert_eq!(
            coverage.len(),
            (width * height) as usize,
            "coverage does not match the region"
        );
        assert!(
            x + width <= self.width && y + height <= self.height,
            "region outside the atlas"
        );
        for row in 0..height {
            let from = (row * width) as usize;
            let to = ((y + row) * self.width + x) as usize;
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
        self.shelf_y + self.shelf_height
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
                width: self.width,
                height: used,
            });
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_fill_a_shelf_then_start_the_next_one() {
        let mut atlas = Atlas::new(16, 16);

        assert_eq!(atlas.allocate(6, 4), Some([0, 0, 6, 4]));
        assert_eq!(atlas.allocate(6, 7), Some([7, 0, 6, 7]));
        assert_eq!(atlas.allocate(6, 3), Some([0, 8, 6, 3]), "a new shelf");
        assert_eq!(atlas.allocate(6, 9), None, "no room below");
        assert_eq!(atlas.allocate(17, 1), None, "wider than the atlas");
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
