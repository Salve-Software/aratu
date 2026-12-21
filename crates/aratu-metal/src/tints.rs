use std::collections::HashMap;
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
use std::ptr::NonNull;

use aratu_scene::{Atlas, Rgba, Shelves};
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFRetained, CFType, CGPoint, CGRect, CGSize};
use objc2_io_surface::{IOSurfaceLockOptions, IOSurfaceRef};
use objc2_quartz_core::CALayer;

use crate::surface::bgra_surface;

/// Texels across a sheet, unless a glyph needs more.
const ACROSS: u32 = 1024;
/// Rows of the smallest sheet, and of each step to a larger one.
const FEWEST_ROWS: u32 = 64;
const MOST_ROWS: u32 = 8192;
const OPTIONS: IOSurfaceLockOptions = IOSurfaceLockOptions::empty();

/// A glyph in a word: its region of the atlas, and where the word has its corner, in texels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Letter {
    pub(crate) region: [u16; 4],
    pub(crate) at: [u16; 2],
}

pub(crate) fn hash_of(color: Rgba, letters: &[Letter]) -> u64 {
    BuildHasherDefault::<DefaultHasher>::default().hash_one((color, letters))
}

/// Words multiplied by their color, once each, on one surface the nodes of text show parts of.
pub(crate) struct Tints {
    sheet: Option<CFRetained<IOSurfaceRef>>,
    shelves: Shelves,
    words: HashMap<Rgba, HashMap<Box<[Letter]>, [u16; 4]>>,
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
            words: HashMap::new(),
            generation,
            locked: false,
            full: false,
        }
    }

    /// An empty sheet half as large again, within 1.25 and 2 times what the words `shown` take.
    pub(crate) fn successor(&self, shown: impl Iterator<Item = [u32; 2]>) -> Self {
        let (mut texels, mut widest, mut tallest) = (0, 0, 0);
        for [width, height] in shown {
            texels += u64::from(width + 1) * u64::from(height + 1);
            widest = widest.max(width);
            tallest = tallest.max(height);
        }
        let across = ACROSS.max(widest.next_power_of_two());
        let wanted = (self.texels() * 3 / 2).clamp(texels * 5 / 4, texels * 2);
        let rows = (wanted.div_ceil(u64::from(across)) as u32).max(tallest);
        let rows = rows.next_multiple_of(FEWEST_ROWS).min(MOST_ROWS);
        Self::on(
            bgra_surface(across, rows),
            Shelves::new(across, rows),
            self.generation.wrapping_add(1),
        )
    }

    /// No sheet at all, for when the glyphs the words were made of moved.
    pub(crate) fn cleared(&self) -> Self {
        Self::on(None, Shelves::default(), self.generation)
    }

    /// Tells this sheet from the ones before it.
    pub(crate) fn generation(&self) -> u32 {
        self.generation
    }

    /// Whether some word found no room since the sheet was made.
    pub(crate) fn is_full(&self) -> bool {
        self.full
    }

    pub(crate) fn texels(&self) -> u64 {
        let (across, down) = self.shelves.size();
        u64::from(across) * u64::from(down)
    }

    /// Where a word of `size` texels is in its color, put there now if it is new; `None` without room.
    pub(crate) fn find(
        &mut self,
        atlas: &Atlas,
        color: Rgba,
        letters: &[Letter],
        size: [u32; 2],
    ) -> Option<[u16; 4]> {
        let words = self.words.entry(color).or_default();
        if let Some(region) = words.get(letters) {
            return Some(*region);
        }
        let region = match self.full {
            true => None,
            false => self.shelves.allocate(size[0], size[1]),
        };
        let Some(region) = region else {
            self.full = true;
            return None;
        };
        words.insert(letters.into(), region);
        let shades = premultiplied(color);
        for letter in letters {
            self.write(atlas, &shades, *letter, region);
        }
        Some(region)
    }

    /// Lays a glyph in its color over what a word has so far, leaving the sheet locked.
    fn write(&mut self, atlas: &Atlas, shades: &Shades, letter: Letter, word: [u16; 4]) {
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
        let [from_x, from_y, width, height] = letter.region.map(usize::from);
        let [left, top, wide, tall] = word.map(usize::from);
        let [x, y] = letter.at.map(usize::from);
        let (width, height) = (width.min(wide - x), height.min(tall - y));
        let across = atlas.size().0 as usize;
        for row in 0..height {
            let coverage = &atlas.pixels()[(from_y + row) * across + from_x..][..width];
            // SAFETY: while locked, the surface maps one `stride`-byte row per row of the sheet at
            // `base`, and the letter was just cut to the word, which was allocated inside it.
            let line = unsafe {
                let first = base.as_ptr().add((top + y + row) * stride + (left + x) * 4);
                std::slice::from_raw_parts_mut(first, width * 4)
            };
            for (texel, &coverage) in line.chunks_exact_mut(4).zip(coverage) {
                if coverage > 0 {
                    lay(texel, shades[usize::from(coverage)]);
                }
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

/// A color at each coverage, premultiplied, as BGRA.
type Shades = [[u8; 4]; 256];

fn premultiplied(Rgba([red, green, blue, alpha]): Rgba) -> Shades {
    let mut shades = [[0; 4]; 256];
    for (coverage, shade) in (0_u32..).zip(&mut shades) {
        *shade = [blue, green, red, 255].map(|channel| {
            let value = u32::from(channel) * u32::from(alpha) * coverage;
            ((value + 32_512) / 65_025) as u8
        });
    }
    shades
}

/// Puts a premultiplied shade over a texel.
fn lay(texel: &mut [u8], shade: [u8; 4]) {
    let through = 255 - u32::from(shade[3]);
    for (under, over) in texel.iter_mut().zip(shade) {
        *under = over + ((u32::from(*under) * through + 127) / 255) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgba = Rgba::rgb(255, 0, 0);

    fn letter(atlas: &mut Atlas, size: u32) -> Letter {
        let region = atlas.allocate(size, size).expect("room in the atlas");
        atlas.write(region, &vec![255; (size * size) as usize]);
        Letter { region, at: [0, 0] }
    }

    fn rows(tints: &Tints) -> u32 {
        tints.shelves.size().1
    }

    #[test]
    fn a_word_is_put_together_once_in_each_color() {
        let mut atlas = Atlas::new(64, 64);
        let a = letter(&mut atlas, 8);
        let b = Letter {
            at: [9, 0],
            ..letter(&mut atlas, 8)
        };
        let mut tints = Tints::default().successor([[17, 8]].into_iter());

        let red = tints.find(&atlas, RED, &[a, b], [17, 8]);
        let blue = tints.find(&atlas, Rgba::rgb(0, 0, 255), &[a, b], [17, 8]);
        let alone = tints.find(&atlas, RED, &[a], [8, 8]);

        assert!(red != blue && red != alone && blue != alone);
        assert_eq!(tints.find(&atlas, RED, &[a, b], [17, 8]), red);
        assert_eq!(
            red.map(|[_, _, width, height]| [width, height]),
            Some([17, 8])
        );
        assert_eq!(rows(&tints), FEWEST_ROWS);
    }

    #[test]
    fn a_new_sheet_has_room_for_a_quarter_more_than_is_shown() {
        let tints = Tints::default().successor([[63, 63]; 40].into_iter());
        assert_eq!(rows(&tints), 256, "160 rows shown");
    }

    #[test]
    fn a_sheet_that_fills_up_grows_until_twice_what_is_shown() {
        let mut atlas = Atlas::new(1024, 256);
        let square = letter(&mut atlas, 63);
        let mut tints = Tints::default();
        let mut sizes = Vec::new();

        for _ in 0..4 {
            tints = tints.successor([[63, 63]; 64].into_iter());
            sizes.push(rows(&tints));
            let mut shade = 0;
            while !tints.is_full() {
                shade += 1;
                let [r, g, ..] = u32::to_le_bytes(shade);
                tints.find(&atlas, Rgba::rgb(r, g, 9), &[square], [63, 63]);
            }
        }

        assert_eq!(sizes, [320, 512, 512, 512], "256 rows shown");
    }

    #[test]
    fn a_word_wider_than_a_sheet_gets_one_that_holds_it() {
        let mut atlas = Atlas::new(2048, 2048);
        let huge = letter(&mut atlas, 1500);
        let mut tints = Tints::default().successor([[1500, 1500]].into_iter());
        let found = tints.find(&atlas, RED, &[huge], [1500, 1500]);
        assert_eq!(found, Some([0, 0, 1500, 1500]));
    }

    #[test]
    fn letters_that_overlap_blend_as_if_drawn_one_after_the_other() {
        let shades = premultiplied(Rgba::rgb(200, 0, 0));
        let mut texel = [0_u8; 4];
        lay(&mut texel, shades[128]);
        assert_eq!(texel, [0, 0, 100, 128]);
        lay(&mut texel, shades[255]);
        assert_eq!(texel, [0, 0, 200, 255], "opaque over anything");
        let mut texel = [0, 0, 100, 128];
        lay(&mut texel, shades[128]);
        assert_eq!(texel, [0, 0, 150, 192], "half of what was, and half more");
    }
}
