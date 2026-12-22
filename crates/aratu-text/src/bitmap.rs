//! Color glyphs that a font keeps as pictures of some sizes, as Android's emoji did up to 12.

use skrifa::bitmap::{BitmapData, BitmapStrikes, Origin};
use skrifa::instance::{LocationRef, Size};
use skrifa::raw::types::GlyphId;
use skrifa::{FontRef, MetadataProvider};

/// How far under the baseline Apple's emoji stand, in ems, which their font says nowhere.
const SUNK: f32 = 0.125;

/// A PNG and the box it goes in at the size asked, in pixels right of the pen and up from it.
#[derive(Debug, PartialEq)]
pub(crate) struct Picture<'a> {
    pub png: &'a [u8],
    pub left: i32,
    pub top: i32,
    pub width: u16,
    pub height: u16,
}

/// The picture of a glyph nearest to `size` pixels per em, a larger one if there is any.
pub(crate) fn find<'a>(font: &FontRef<'a>, glyph: u16, size: f32) -> Option<Picture<'a>> {
    let strikes = BitmapStrikes::new(font);
    let glyph = strikes.glyph_for_size(Size::new(size), GlyphId::from(glyph))?;
    let BitmapData::Png(png) = glyph.data else {
        return None;
    };
    let units = font.metrics(Size::unscaled(), LocationRef::default());
    let em = size / f32::from(units.units_per_em.max(1));
    let (across, down) = (size / glyph.ppem_x, size / glyph.ppem_y);
    let height = glyph.height as f32 * down;
    let base = glyph.bearing_y * em + glyph.inner_bearing_y * down;
    let top = match glyph.placement_origin {
        Origin::TopLeft => base,
        Origin::BottomLeft if base == 0.0 => height - SUNK * size,
        Origin::BottomLeft => base + height,
    };
    let side = |length: f32| length.round().max(1.0) as u16;
    Some(Picture {
        png,
        left: (glyph.bearing_x * em + glyph.inner_bearing_x * across).round() as i32,
        top: top.round() as i32,
        width: side(glyph.width as f32 * across),
        height: side(height),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font with nothing but pictures of glyph 1, one for each size in pixels per em.
    fn font(sizes: &[(u8, &[u8])]) -> Vec<u8> {
        let mut data = 0x0003_0000_u32.to_be_bytes().to_vec();
        let (mut records, mut indices) = (Vec::new(), Vec::new());
        let first = 8 + 48 * sizes.len();
        for (size, png) in sizes {
            let start = first + indices.len();
            let glyph = data.len();
            data.extend([*size, *size, 1, size - 2, size + 1]);
            data.extend((png.len() as u32).to_be_bytes());
            data.extend_from_slice(png);

            for number in [start as u32, 24, 1, 0] {
                records.extend(number.to_be_bytes());
            }
            records.extend([0; 24]);
            for glyph in [1_u16, 1] {
                records.extend(glyph.to_be_bytes());
            }
            records.extend([*size, *size, 32, 1]);

            for glyph in [1_u16, 1] {
                indices.extend(glyph.to_be_bytes());
            }
            indices.extend(8_u32.to_be_bytes());
            for format in [1_u16, 17] {
                indices.extend(format.to_be_bytes());
            }
            for offset in [glyph as u32, 0, (data.len() - glyph) as u32] {
                indices.extend(offset.to_be_bytes());
            }
        }
        let mut places = 0x0003_0000_u32.to_be_bytes().to_vec();
        places.extend((sizes.len() as u32).to_be_bytes());
        places.extend(records);
        places.extend(indices);
        with_tables(&[(b"CBDT", data), (b"CBLC", places)])
    }

    fn with_tables(tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut font = 0x0001_0000_u32.to_be_bytes().to_vec();
        font.extend((tables.len() as u16).to_be_bytes());
        font.extend([0; 6]);
        let mut at = 12 + 16 * tables.len();
        for (tag, table) in tables {
            font.extend_from_slice(*tag);
            for number in [0, at as u32, table.len() as u32] {
                font.extend(number.to_be_bytes());
            }
            at += table.len();
        }
        font.extend(tables.iter().flat_map(|(_, table)| table));
        font
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn an_emoji_of_the_system_stands_a_little_under_the_baseline() {
        let file = std::fs::read("/System/Library/Fonts/Apple Color Emoji.ttc");
        let file = file.expect("the emoji of the system");
        let font = FontRef::from_index(&file, 0).expect("a font");
        let glyph = font.charmap().map('🎉').expect("a party");
        let glyph = u16::try_from(glyph.to_u32()).expect("a glyph");
        let picture = find(&font, glyph, 48.0).expect("a picture");
        assert_eq!((picture.left, picture.top), (0, 42));
        assert_eq!((picture.width, picture.height), (48, 48));
    }

    #[test]
    fn the_picture_nearest_to_the_size_is_fit_to_it() {
        let font = font(&[(20, b"small"), (40, b"large")]);
        let font = FontRef::new(&font).expect("a font");
        let found = |size| find(&font, 1, size).expect("a picture");
        let picture = |png, left, top, side| Picture {
            png,
            left,
            top,
            width: side,
            height: side,
        };
        assert_eq!(found(20.0), picture(b"small", 1, 18, 20));
        assert_eq!(found(10.0), picture(b"small", 1, 9, 10));
        assert_eq!(found(30.0), picture(b"large", 1, 29, 30));
        assert_eq!(found(80.0), picture(b"large", 2, 76, 80), "none is larger");
        assert_eq!(find(&font, 2, 20.0), None, "a glyph with no picture");
    }
}
