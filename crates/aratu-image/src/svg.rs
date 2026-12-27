//! Rasterizes SVG at the size it is shown.

use aratu_scene::Image;
use aratu_vector::{Drawing, Rasterizer};

use crate::{Coverage, Error, Frame, LARGEST, Size};

pub(crate) fn is_svg(bytes: &[u8]) -> bool {
    let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    text.trim_ascii_start().starts_with(b"<")
}

fn read(bytes: &[u8]) -> Result<(Drawing, [f32; 2]), Error> {
    let svg = str::from_utf8(bytes).map_err(|_| Error::Unknown)?;
    let read = aratu_svg::parse(svg).zip(aratu_svg::size_of(svg));
    read.ok_or(Error::Unknown)
}

pub(crate) fn size_of(bytes: &[u8]) -> Option<[f32; 2]> {
    let whole = str::from_utf8(bytes);
    let whole = whole.or_else(|cut| str::from_utf8(&bytes[..cut.valid_up_to()]));
    aratu_svg::size_of(whole.ok()?)
}

pub(crate) fn cover(bytes: &[u8], frame: &Frame) -> Result<Coverage, Error> {
    let (drawing, _) = read(bytes)?;
    Ok(frame.coverage(drawing.size, |spot| {
        drawing.cover_box(spot.ends, spot.size, &mut Rasterizer::default())
    }))
}

pub(crate) fn decode(bytes: &[u8], size: Size) -> Result<Image, Error> {
    let (drawing, own) = read(bytes)?;
    let [width, height] = rendered_size(own, size);
    Image::new(width, height, drawing.paint([width, height])).ok_or(Error::Empty)
}

pub(crate) fn decode_at(bytes: &[u8], scale: f32) -> Result<(Image, [f32; 2]), Error> {
    let (drawing, own) = read(bytes)?;
    let [width, height] = scaled(own, scale);
    let image = Image::new(width, height, drawing.paint([width, height]));
    Ok((image.ok_or(Error::Empty)?, own))
}

fn rendered_size([width, height]: [f32; 2], size: Size) -> [u32; 2] {
    let part = |across: u32, down: u32| [across as f32 / width, down as f32 / height];
    let scale = match size {
        Size::Whole => 1.0,
        Size::Covering(across, down) => part(across, down).into_iter().fold(0.0, f32::max),
        Size::Within(across, down) => part(across, down).into_iter().fold(f32::MAX, f32::min),
    };
    scaled([width, height], scale)
}

fn scaled(size: [f32; 2], scale: f32) -> [u32; 2] {
    let scale = scale.min(LARGEST as f32 / size[0].max(size[1]));
    size.map(|side| ((side * scale).round() as u32).clamp(1, LARGEST))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALVES: &[u8] = b"\xef\xbb\xbf <?xml version='1.0'?>
        <svg viewBox='0 0 20 10'><path d='M0 0h10v10H0z' fill='#f00'/>
        <path d='M10 0h10v10H10z' fill='#00f' opacity='.5'/></svg>";

    #[test]
    fn a_drawing_is_made_as_large_as_it_shows() {
        assert!(is_svg(HALVES) && !is_svg(b"\x89PNG") && !is_svg(b""));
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
        let pixels = image.pixels();
        let texel = |x: usize, y: usize| &pixels[(y * 100 + x) * 4..][..4];
        assert_eq!(texel(49, 25), [255, 0, 0, 255]);
        assert_eq!(texel(50, 25), [0, 0, 128, 128]);
    }

    #[test]
    fn a_drawing_that_asks_for_a_size_has_it() {
        let svg = b"<svg width='6' viewBox='0 0 20 10'><path d='M0 0h20v10H0z'/></svg>";
        let image = decode(svg, Size::Whole).expect("a drawing");
        assert_eq!((image.width(), image.height()), (6, 3));
        let (image, points) = decode_at(svg, 2.0).expect("a drawing");
        assert_eq!((image.width(), image.height(), points), (12, 6, [6.0, 3.0]));
        assert!(
            image
                .pixels()
                .iter()
                .skip(3)
                .step_by(4)
                .all(|alpha| *alpha == 255)
        );
    }

    #[test]
    fn a_text_that_is_no_drawing_is_no_image() {
        for text in [&b"<html></html>"[..], b"<svg/>", b"<\xff>"] {
            assert!(matches!(decode(text, Size::Whole), Err(Error::Unknown)));
        }
    }
}
