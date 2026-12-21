use std::collections::{HashMap, HashSet};
use std::ptr::NonNull;

use aratu_scene::{Atlas, GlyphStyle, Rgba, Shelves};
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFRetained, CFType, CGPoint, CGRect, CGSize};
use objc2_io_surface::{IOSurfaceLockOptions, IOSurfaceRef};
use objc2_quartz_core::CALayer;

use crate::surface::bgra_surface;

/// Texels across a sheet, unless a glyph needs more.
const ACROSS: u32 = 1024;
const FEWEST_ROWS: u32 = 64;
const MOST_ROWS: u32 = 8192;
const OPTIONS: IOSurfaceLockOptions = IOSurfaceLockOptions::empty();

type Key = ([u16; 4], Rgba);

/// Glyphs multiplied by their color, once each, on one surface the glyph nodes show parts of.
pub(crate) struct Tints {
    sheet: Option<CFRetained<IOSurfaceRef>>,
    shelves: Shelves,
    regions: HashMap<Key, [u16; 4]>,
    generation: u32,
    locked: bool,
    full: bool,
}

impl Default for Tints {
    fn default() -> Self {
        Self::on(None, Shelves::default(), 0)
    }
}

impl Tints {
    fn on(sheet: Option<CFRetained<IOSurfaceRef>>, shelves: Shelves, generation: u32) -> Self {
        Self {
            sheet,
            shelves,
            regions: HashMap::new(),
            generation,
            locked: false,
            full: false,
        }
    }

    /// An empty sheet twice as large, within two and eight times what the glyphs `shown` take.
    pub(crate) fn successor(&self, shown: impl Iterator<Item = GlyphStyle>) -> Self {
        let mut counted = HashSet::new();
        let (mut texels, mut widest, mut tallest) = (0, 0, 0);
        for style in shown {
            if counted.insert((style.atlas, style.color)) {
                let [_, _, width, height] = style.atlas.map(u32::from);
                texels += u64::from(width + 1) * u64::from(height + 1);
                widest = widest.max(width);
                tallest = tallest.max(height);
            }
        }
        let across = ACROSS.max(widest.next_power_of_two());
        let wanted = (2 * self.texels()).clamp(2 * texels, 8 * texels);
        let rows = wanted.div_ceil(u64::from(across)).next_power_of_two();
        let rows = (rows as u32)
            .max(tallest.next_power_of_two())
            .clamp(FEWEST_ROWS, MOST_ROWS);
        Self::on(
            bgra_surface(across, rows),
            Shelves::new(across, rows),
            self.generation.wrapping_add(1),
        )
    }

    /// Tells this sheet from the ones before it.
    pub(crate) fn generation(&self) -> u32 {
        self.generation
    }

    /// Whether some glyph found no room since the sheet was made.
    pub(crate) fn is_full(&self) -> bool {
        self.full
    }

    pub(crate) fn texels(&self) -> u64 {
        let (across, down) = self.shelves.size();
        u64::from(across) * u64::from(down)
    }

    /// Where the glyph is in its color, tinted now if it is new; `None` without room for it.
    pub(crate) fn find(&mut self, atlas: &Atlas, style: &GlyphStyle) -> Option<[u16; 4]> {
        let key = (style.atlas, style.color);
        if let Some(region) = self.regions.get(&key) {
            return Some(*region);
        }
        let [_, _, width, height] = style.atlas.map(u32::from);
        let region = match self.full {
            true => None,
            false => self.shelves.allocate(width, height),
        };
        let Some(region) = region else {
            self.full = true;
            return None;
        };
        self.write(atlas, style, region);
        self.regions.insert(key, region);
        Some(region)
    }

    /// Multiplies a glyph's coverage by its color, leaving the sheet locked.
    fn write(&mut self, atlas: &Atlas, style: &GlyphStyle, region: [u16; 4]) {
        let Some(sheet) = &self.sheet else { return };
        if !self.locked {
            // SAFETY: a null seed is allowed.
            self.locked = unsafe { sheet.lock(OPTIONS, std::ptr::null_mut()) } == 0;
        }
        if !self.locked {
            return;
        }
        let stride = sheet.bytes_per_row();
        let base: NonNull<u8> = sheet.base_address().cast();
        let [from_x, from_y, width, height] = style.atlas.map(usize::from);
        let [x, y, ..] = region.map(usize::from);
        let across = atlas.size().0 as usize;
        let Rgba([red, green, blue, alpha]) = style.color;
        let tinted = |channel: u8, coverage: u8| -> u8 {
            let value = u32::from(channel) * u32::from(alpha) * u32::from(coverage);
            ((value + 32_512) / 65_025) as u8
        };
        for row in 0..height {
            let coverage = &atlas.pixels()[(from_y + row) * across + from_x..][..width];
            // SAFETY: while locked, the surface maps one `stride`-byte row per row of the sheet at
            // `base`, and the region was allocated inside it.
            let line = unsafe {
                let first = base.as_ptr().add((y + row) * stride + x * 4);
                std::slice::from_raw_parts_mut(first, width * 4)
            };
            for (texel, &coverage) in line.chunks_exact_mut(4).zip(coverage) {
                texel.copy_from_slice(&[
                    tinted(blue, coverage),
                    tinted(green, coverage),
                    tinted(red, coverage),
                    tinted(255, coverage),
                ]);
            }
        }
    }

    /// Lets the compositor read what was written since the last call.
    pub(crate) fn unlock(&mut self) {
        if let Some(sheet) = &self.sheet
            && std::mem::take(&mut self.locked)
        {
            // SAFETY: the surface was locked with these same options.
            unsafe { sheet.unlock(OPTIONS, std::ptr::null_mut()) };
        }
    }

    /// Points a node at a region, and first at the sheet when it shows something else.
    pub(crate) fn show(&self, node: &CALayer, region: [u16; 4], replace: bool) {
        if replace && let Some(sheet) = &self.sheet {
            let contents: &CFType = sheet;
            let contents: &AnyObject = contents.as_ref();
            // SAFETY: an `IOSurface` is one of the object types a layer accepts as its contents.
            unsafe { node.setContents(Some(contents)) };
        }
        let [x, y, width, height] = region.map(f64::from);
        let (across, down) = self.shelves.size();
        let (across, down) = (f64::from(across), f64::from(down));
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glyph(atlas: &mut Atlas, size: u32, color: Rgba) -> GlyphStyle {
        let [x, y, width, height] = atlas.allocate(size, size).expect("room in the atlas");
        let coverage = vec![255; (size * size) as usize];
        atlas.write([x, y, width, height], &coverage);
        GlyphStyle::new(x, y, width, height, color)
    }

    fn rows(tints: &Tints) -> u32 {
        tints.shelves.size().1
    }

    #[test]
    fn a_glyph_is_tinted_once_in_each_color() {
        let mut atlas = Atlas::new(64, 64);
        let red = glyph(&mut atlas, 8, Rgba::rgb(255, 0, 0));
        let blue = GlyphStyle {
            color: Rgba::rgb(0, 0, 255),
            ..red
        };
        let mut tints = Tints::default().successor([red, blue].into_iter());

        let first = tints.find(&atlas, &red);
        let second = tints.find(&atlas, &blue);

        assert_ne!(first, second);
        assert_eq!(tints.find(&atlas, &red), first);
        assert_eq!(tints.regions.len(), 2);
        assert_eq!(rows(&tints), FEWEST_ROWS);
    }

    #[test]
    fn a_new_sheet_has_room_for_twice_what_is_shown() {
        let mut atlas = Atlas::new(1024, 4096);
        for _ in 0..200 {
            glyph(&mut atlas, 100, Rgba::BLACK);
        }
        let shown: Vec<GlyphStyle> = (0..40)
            .map(|_| glyph(&mut atlas, 63, Rgba::BLACK))
            .collect();
        let twice = shown.iter().chain(&shown).copied();

        let tints = Tints::default().successor(twice);

        assert_eq!(rows(&tints), 512, "160 rows shown, counted once");
    }

    #[test]
    fn a_sheet_that_fills_up_doubles_until_eight_times_what_is_shown() {
        let mut atlas = Atlas::new(1024, 4096);
        let shown: Vec<GlyphStyle> = (0..16)
            .map(|_| glyph(&mut atlas, 63, Rgba::BLACK))
            .collect();
        let mut tints = Tints::default();
        let mut sizes = Vec::new();

        for _ in 0..5 {
            tints = tints.successor(shown.iter().copied());
            sizes.push(rows(&tints));
            let mut shade = 0;
            while !tints.is_full() {
                shade += 1;
                let [r, g, ..] = u32::to_le_bytes(shade);
                let color = Rgba::rgb(r, g, 9);
                tints.find(&atlas, &GlyphStyle { color, ..shown[0] });
            }
        }

        assert_eq!(sizes, [128, 256, 512, 512, 512]);
    }

    #[test]
    fn a_glyph_wider_than_a_sheet_gets_one_that_holds_it() {
        let mut atlas = Atlas::new(2048, 2048);
        let huge = glyph(&mut atlas, 1500, Rgba::BLACK);

        let mut tints = Tints::default().successor([huge].into_iter());

        assert_eq!(tints.find(&atlas, &huge), Some([0, 0, 1500, 1500]));
    }
}
