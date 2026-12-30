//! Images for the app itself: what size one has, its pixels, others made of it, and files.
//!
//! What goes over all the pixels of a photo takes a while, which `background` takes off the screen:
//!
//! ```no_run
//! # use aratu_ui::{background, images::{self, Format, Size}};
//! # async fn upload(photo: Vec<u8>) -> Result<Vec<u8>, images::Error> {
//! let smaller = background(move || {
//!     let photo = images::decode(&photo, Size::Within(1_600, 1_600))?;
//!     images::encode(&photo, Format::Jpeg(80))
//! });
//! smaller.await
//! # }
//! ```

mod picture;

use std::borrow::Cow;

use aratu_scene::Rgba;

use crate::Image;
use crate::canvas::{Canvas, Sketch};

pub use aratu_image::{Error, Size, crop, draw_over, mirror, resize, size_of, turn};
#[doc(hidden)]
pub use picture::apart::{Apart, color_of_window, draw_apart};
#[doc(hidden)]
pub use picture::{Carried, carry_to_pictures};
pub use picture::{Picture, picture};

const BEST: u8 = 100;

/// How an image is written. The quality of a format that loses some of it goes from 0 to 100.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Png,
    /// It has no clear parts: they are white.
    Jpeg(u8),
    /// Written by iOS and macOS alone.
    Heic(u8),
}

/// Decodes a file, upright and in sRGB, in as many pixels as it has or fewer.
pub fn decode(file: &[u8], size: Size) -> Result<Image, Error> {
    aratu_image::decode_whole(file, size, aratu_shell::image_decoder())
}

/// Decodes a file as `decode` does, unless it is an SVG, whose reader this does without.
#[doc(hidden)]
pub fn decode_pixels(file: &[u8], size: Size) -> Result<Image, Error> {
    aratu_image::decode_pixels(file, size, aratu_shell::image_decoder())
}

/// Encodes an image. `Error::Unwritable` if the system does not write that format.
pub fn encode(image: &Image, format: Format) -> Result<Vec<u8>, Error> {
    let encoders = aratu_shell::image_encoders();
    let (encode, image, quality) = match format {
        Format::Png => return Ok(aratu_image::encode_png(image)),
        Format::Jpeg(quality) => (encoders.jpeg, over_white(image), quality),
        Format::Heic(quality) => (encoders.heic, Cow::Borrowed(image), quality),
    };
    let encode = encode.ok_or(Error::Unwritable)?;
    encode(&image, quality.min(BEST)).ok_or(Error::Unwritable)
}

fn over_white(image: &Image) -> Cow<'_, Image> {
    let is_solid = image
        .pixels()
        .iter()
        .skip(3)
        .step_by(4)
        .all(|alpha| *alpha == 255);
    if is_solid {
        return Cow::Borrowed(image);
    }
    let size = [image.width(), image.height()];
    let white = blank(size, Rgba::WHITE);
    Cow::Owned(draw_over(&white, image, [0, 0], size))
}

/// Makes an image of one color. No side is shorter than a pixel.
pub fn blank(size: [u32; 2], color: Rgba) -> Image {
    let [width, height] = size.map(|side| side.max(1));
    let Rgba([red, green, blue, alpha]) = color;
    let premultiplied = |channel: u8| (u16::from(channel) * u16::from(alpha) + 127) / 255;
    let [red, green, blue] = [red, green, blue].map(|channel| premultiplied(channel) as u8);
    let texels = [red, green, blue, alpha].repeat(width as usize * height as usize);
    Image::new(width, height, texels).expect("as many texels as its size says")
}

/// Draws an image as a `canvas` does an element of this size, with `scale` pixels in each point. Its
/// texts have the size that is written, whatever text size the user chose.
pub fn draw(size: [f32; 2], scale: f32, draw: impl FnOnce(&mut Canvas)) -> Image {
    let pixels = size.map(|side| ((side * scale).round() as u32).max(1));
    let [width, height] = pixels;
    let scale = (width as f32 / size[0]).min(height as f32 / size[1]);
    let sketch = Sketch::of_image(size, scale, draw);
    let texels = sketch.drawing.paint(pixels);
    Image::new(width, height, texels).unwrap_or_else(|| blank(pixels, Rgba::TRANSPARENT))
}

/// Returns what puts an image where the screen reads it from, which takes as long as a copy: for one that
/// is drawn in `background`, there.
#[doc(hidden)]
pub fn placer() -> fn(Image) -> Image {
    crate::host::pictures::loading::placer()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Path;

    const RED: Rgba = Rgba::rgb(220, 30, 30);

    fn texel(image: &Image, [x, y]: [u32; 2]) -> [u8; 4] {
        let at = ((y * image.width() + x) * 4) as usize;
        image.pixels()[at..at + 4].try_into().expect("four bytes")
    }

    #[test]
    fn an_image_goes_to_a_file_and_back() {
        let image = blank([6, 4], Rgba::new(200, 100, 0, 128));
        let file = encode(&image, Format::Png).expect("a PNG");
        assert_eq!(size_of(&file), Some([6.0, 4.0]));
        assert_eq!(decode(&file, Size::Whole).expect("an image"), image);
        assert!(matches!(decode(b"words", Size::Whole), Err(Error::Unknown)));
    }

    #[test]
    #[cfg(target_vendor = "apple")]
    fn the_clear_parts_of_a_jpeg_are_white() {
        let half = |canvas: &mut Canvas| {
            let left = Path::rect(crate::Rect::new(0.0, 0.0, 16.0, 32.0));
            canvas.fill(&left, RED);
        };
        let image = draw([32.0, 32.0], 1.0, half);
        let file = encode(&image, Format::Jpeg(100)).expect("a JPEG");
        let read = decode(&file, Size::Whole).expect("an image");
        let is_near = |at: [u32; 2], color: [u8; 4]| {
            let channels = texel(&read, at).into_iter().zip(color);
            channels
                .into_iter()
                .all(|(one, other)| one.abs_diff(other) < 6)
        };
        assert!(
            is_near([4, 16], [220, 30, 30, 255]),
            "{:?}",
            texel(&read, [4, 16])
        );
        assert!(is_near([28, 16], [255; 4]), "{:?}", texel(&read, [28, 16]));
        let heic = encode(&image, Format::Heic(200)).expect("a HEIC");
        assert_eq!(size_of(&heic), Some([32.0, 32.0]));
    }

    #[test]
    fn a_drawing_becomes_an_image_at_any_scale() {
        for scale in [1.0, 2.0, 3.0] {
            let image = draw([10.0, 8.0], scale, |canvas| {
                assert_eq!(canvas.size(), [10.0, 8.0]);
                canvas.fill(&Path::circle([5.0, 4.0], 3.0), RED);
            });
            let [width, height] = [10.0, 8.0].map(|side| (side * scale) as u32);
            assert_eq!((image.width(), image.height()), (width, height));
            assert_eq!(texel(&image, [width / 2, height / 2]), RED.0);
            assert_eq!(texel(&image, [0, 0]), [0; 4]);
        }
        let nothing = draw([0.0, 5.0], 1.0, |_| panic!("there is no room"));
        assert_eq!((nothing.width(), nothing.height()), (1, 5));
    }
}
