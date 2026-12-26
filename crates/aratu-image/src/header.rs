//! The size of an image, from the first bytes of its file.

use crate::{PNG, svg};

const JPEG: &[u8] = b"\xff\xd8\xff";
const EXIF: &[u8] = b"Exif\0\0";
const ORIENTATION: u16 = 0x0112;
// Orientations from this one on swap rows and columns.
const FIRST_ON_ITS_SIDE: u16 = 5;

/// Returns the size that an image is seen in, in pixels, or in points if it is an SVG. The first bytes
/// of a file are enough: `None` until they are here, or if they are of no format that is known.
pub fn size_of(bytes: &[u8]) -> Option<[f32; 2]> {
    let size = if bytes.starts_with(PNG) {
        [big(bytes, 16, 4)?, big(bytes, 20, 4)?]
    } else if bytes.starts_with(JPEG) {
        size_of_jpeg(bytes)?
    } else if bytes.starts_with(b"GIF8") {
        [little(bytes, 6, 2)?, little(bytes, 8, 2)?]
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12)? == b"WEBP" {
        size_of_webp(bytes)?
    } else if bytes.starts_with(b"BM") {
        let height = little(bytes, 22, 4)?.cast_signed();
        [little(bytes, 18, 4)?, height.unsigned_abs()]
    } else if bytes.get(4..8) == Some(b"ftyp") {
        size_of_heif(bytes)?
    } else if svg::is_svg(bytes) {
        return svg::size_of(bytes);
    } else {
        return None;
    };
    let has_pixels = size.iter().all(|side| *side > 0);
    has_pixels.then(|| size.map(|side| side as f32))
}

fn big(bytes: &[u8], at: usize, length: usize) -> Option<u32> {
    let number = bytes.get(at..at.checked_add(length)?)?;
    Some(
        number
            .iter()
            .fold(0, |sum, byte| sum << 8 | u32::from(*byte)),
    )
}

fn little(bytes: &[u8], at: usize, length: usize) -> Option<u32> {
    let number = bytes.get(at..at.checked_add(length)?)?;
    let digits = number.iter().rev();
    Some(digits.fold(0, |sum, byte| sum << 8 | u32::from(*byte)))
}

fn size_of_jpeg(bytes: &[u8]) -> Option<[u32; 2]> {
    let (mut at, mut is_on_its_side) = (2, false);
    loop {
        let marker = big(bytes, at, 2)?;
        if marker == 0xffff {
            at += 1;
            continue;
        }
        let content = at + 4;
        let is_frame = (0xffc0..=0xffcf).contains(&marker);
        if is_frame && ![0xffc4, 0xffc8, 0xffcc].contains(&marker) {
            let [height, width] = [big(bytes, content + 1, 2)?, big(bytes, content + 3, 2)?];
            return Some(if is_on_its_side {
                [height, width]
            } else {
                [width, height]
            });
        }
        if marker >> 8 != 0xff || matches!(marker, 0xffd9 | 0xffda) {
            return None;
        }
        let length = big(bytes, at + 2, 2)? as usize;
        if marker == 0xffe1 {
            let segment = bytes.get(content..(at + 2 + length).min(bytes.len()))?;
            let exif = segment.strip_prefix(EXIF).and_then(orientation);
            is_on_its_side |= exif.is_some_and(|told| told >= FIRST_ON_ITS_SIDE);
        }
        at += 2 + length;
    }
}

fn orientation(tiff: &[u8]) -> Option<u16> {
    let number = if tiff.starts_with(b"II") { little } else { big };
    let first = number(tiff, 4, 4)? as usize;
    let count = number(tiff, first, 2)? as usize;
    let entries = (0..count).map(|entry| first + 2 + entry * 12);
    let mut entries = entries.take_while(|entry| *entry < tiff.len());
    let entry = entries.find(|entry| number(tiff, *entry, 2) == Some(ORIENTATION.into()))?;
    u16::try_from(number(tiff, entry + 8, 2)?).ok()
}

fn size_of_webp(bytes: &[u8]) -> Option<[u32; 2]> {
    match bytes.get(12..16)? {
        b"VP8 " => Some(
            [26, 28]
                .map(|at| little(bytes, at, 2))
                .map(|side| side.map(|side| side & 0x3fff)),
        )
        .and_then(|[width, height]| Some([width?, height?])),
        b"VP8L" => {
            let bits = little(bytes, 21, 4)?;
            Some([(bits & 0x3fff) + 1, (bits >> 14 & 0x3fff) + 1])
        }
        b"VP8X" => Some([little(bytes, 24, 3)? + 1, little(bytes, 27, 3)? + 1]),
        _ => None,
    }
}

struct IsoBox<'a> {
    kind: &'a [u8],
    content: &'a [u8],
}

fn boxes(mut bytes: &[u8]) -> impl Iterator<Item = IsoBox<'_>> {
    std::iter::from_fn(move || {
        let (told, kind) = (big(bytes, 0, 4)? as usize, bytes.get(4..8)?);
        let length = if told == 0 { bytes.len() } else { told.max(8) };
        let end = length.min(bytes.len());
        let content = &bytes[8..end];
        bytes = &bytes[end..];
        Some(IsoBox { kind, content })
    })
}

// A photo of a phone is made of tiles, and may have a smaller picture of itself: the largest is it.
fn size_of_heif(bytes: &[u8]) -> Option<[u32; 2]> {
    let inside = |bytes, kind: &[u8]| boxes(bytes).find(|it| it.kind == kind).map(|it| it.content);
    let meta = inside(bytes, b"meta")?.get(4..)?;
    let properties = inside(inside(meta, b"iprp")?, b"ipco")?;
    let sizes = boxes(properties).filter(|it| it.kind == b"ispe");
    let sizes = sizes.filter_map(|it| Some([big(it.content, 4, 4)?, big(it.content, 8, 4)?]));
    let [width, height] =
        sizes.max_by_key(|[width, height]| u64::from(*width) * u64::from(*height))?;
    let turns = inside(properties, b"irot").and_then(|content| content.first());
    let is_on_its_side = turns.is_some_and(|turns| turns % 2 == 1);
    Some(if is_on_its_side {
        [height, width]
    } else {
        [width, height]
    })
}

#[cfg(test)]
mod tests {
    use aratu_scene::Image;

    use super::*;
    use crate::encode_png;

    const HALVES: &[u8] = include_bytes!("../tests/fixtures/halves.jpg");
    const TURNED: &[u8] = include_bytes!("../tests/fixtures/turned.jpg");
    const HEIC: &[u8] = include_bytes!("../tests/fixtures/halves.heic");

    fn webp(kind: &[u8], rest: &[u8]) -> Vec<u8> {
        [b"RIFF\0\0\0\0WEBP", kind, &[0; 4], rest].concat()
    }

    #[test]
    fn a_photo_has_the_size_that_it_is_seen_in() {
        assert_eq!(size_of(HALVES), Some([32.0, 16.0]));
        assert_eq!(size_of(TURNED), Some([16.0, 32.0]), "taken on its side");
        assert_eq!(size_of(HEIC), Some([32.0, 16.0]));
        let image = Image::new(3, 5, vec![0; 60]).expect("a small image");
        assert_eq!(size_of(&encode_png(&image)), Some([3.0, 5.0]));
    }

    #[test]
    fn other_formats_tell_their_sizes_too() {
        let bmp = [
            b"BM",
            &[0; 16][..],
            &300_i32.to_le_bytes(),
            &(-200_i32).to_le_bytes(),
        ]
        .concat();
        let lossy = webp(b"VP8 ", &[0, 0, 0, 0x9d, 1, 0x2a, 0x2c, 1, 200, 0x40]);
        let lossless = webp(
            b"VP8L",
            &[&[0x2f][..], &(0x12b_u32 | 0xc7 << 14).to_le_bytes()].concat(),
        );
        let extended = webp(b"VP8X", &[0, 0, 0, 0, 0x2b, 1, 0, 199, 0, 0]);
        let gif = b"GIF89a\x2c\x01\xc8\x00".to_vec();
        for file in [bmp, lossy, lossless, extended, gif] {
            assert_eq!(
                size_of(&file),
                Some([300.0, 200.0]),
                "{:?}",
                &file[..16.min(file.len())]
            );
        }
    }

    #[test]
    fn a_drawing_has_the_size_that_it_asks_for() {
        let sized = br#"<?xml version="1.0"?><svg stroke-width="2" width="24px" height="16">"#;
        assert_eq!(size_of(sized), Some([24.0, 16.0]));
        let of_box = br#"<svg viewBox="0 0 48 32" fill="none"><path width="9" height="9"/>"#;
        assert_eq!(size_of(of_box), Some([48.0, 32.0]));
    }

    #[test]
    fn a_file_that_is_still_coming_has_no_size_or_the_right_one() {
        for file in [HALVES, TURNED, HEIC] {
            let whole = size_of(file);
            let known = (0..file.len()).filter(|end| {
                let size = size_of(&file[..*end]);
                assert!(size.is_none() || size == whole, "{size:?} in {end} bytes");
                size.is_some()
            });
            assert!(known.count() > 0);
        }
        assert_eq!(size_of(b""), None);
        assert_eq!(size_of(b"no image at all"), None);
    }

    #[test]
    fn a_damaged_file_does_not_stop_the_app() {
        for file in [HALVES, TURNED, HEIC] {
            aratu_damage::read_damaged(file, |copy| {
                let _ = size_of(copy);
            });
        }
    }
}
