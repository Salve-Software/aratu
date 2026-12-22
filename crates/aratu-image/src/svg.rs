//! Drawings, which are made as large as they are shown and not shrunk from what they are.

use aratu_scene::Image;
use aratu_vector::Drawing;

use crate::{Error, LARGEST, Size};

/// Whether these are the bytes of a text of tags, as no other image starts.
pub(crate) fn is_one(bytes: &[u8]) -> bool {
    let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    text.trim_ascii_start().starts_with(b"<")
}

pub(crate) fn decode(bytes: &[u8], size: Size) -> Result<Image, Error> {
    let svg = str::from_utf8(bytes).map_err(|_| Error::Unknown)?;
    let drawing = Drawing::read(svg).ok_or(Error::Unknown)?;
    let [width, height] = side_of(drawing.size, size);
    let map = drawing.fitted([width, height].map(|side| side as f32));
    Image::new(width, height, drawing.paint(map, [width, height])).ok_or(Error::Empty)
}

/// How large a drawing is made: in its shape, as large as is wanted and not past `LARGEST`.
fn side_of([width, height]: [f32; 2], size: Size) -> [u32; 2] {
    let part = |across: u32, down: u32| [across as f32 / width, down as f32 / height];
    let scale = match size {
        Size::Whole => 1.0,
        Size::Covering(across, down) => part(across, down).into_iter().fold(0.0, f32::max),
        Size::Within(across, down) => part(across, down).into_iter().fold(f32::MAX, f32::min),
    };
    let scale = scale.min(LARGEST as f32 / width.max(height));
    [width, height].map(|side| ((side * scale).round() as u32).clamp(1, LARGEST))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALVES: &[u8] = b"\xef\xbb\xbf <?xml version='1.0'?>
        <svg viewBox='0 0 20 10'><path d='M0 0h10v10H0z' fill='#f00'/>
        <path d='M10 0h10v10H10z' fill='#00f' opacity='.5'/></svg>";

    #[test]
    fn a_drawing_is_made_as_large_as_it_shows() {
        assert!(is_one(HALVES) && !is_one(b"\x89PNG") && !is_one(b""));
        for (size, width, height) in [
            (Size::Whole, 20, 10),
            (Size::Covering(100, 100), 200, 100),
            (Size::Within(100, 100), 100, 50),
            (Size::Covering(9_000, 1), 4_096, 2_048),
            (Size::Within(1, 1), 1, 1),
        ] {
            let image = decode(HALVES, size).expect("a drawing");
            assert_eq!((image.width(), image.height()), (width, height), "{size:?}");
        }
        let image = decode(HALVES, Size::Within(100, 100)).expect("a drawing");
        let texel = |x: usize, y: usize| &image.pixels()[(y * 100 + x) * 4..][..4];
        assert_eq!(texel(49, 25), [255, 0, 0, 255]);
        assert_eq!(texel(50, 25), [0, 0, 128, 128]);
    }

    #[test]
    fn a_text_that_is_no_drawing_is_no_image() {
        for text in [&b"<html></html>"[..], b"<svg/>", b"<\xff>"] {
            assert!(matches!(decode(text, Size::Whole), Err(Error::Unknown)));
        }
    }
}
