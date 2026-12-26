//! Decodes images into premultiplied RGBA at the size they are shown, off the main thread, or into
//! how much of each pixel they cover, and encodes them as PNG.

mod coverage;
mod decoder;
mod edit;
mod header;
mod jpeg;
mod own_size;
mod resize;
mod shade;
mod svg;

use std::cell::Cell;
use std::io::Cursor;

use aratu_scene::Image;

pub use coverage::{Coverage, Fit, Frame, Spot, cover, is_quick_to_cover};
pub use decoder::{Decoded, Decoder, Form, Made, Request, Source, Submitter};
pub use edit::{crop, draw_over, mirror, resize, resize_part, turn};
pub use header::size_of;
pub use own_size::{Middle, OwnSize};
pub use shade::{Shade, Shading};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the data is no image that can be read here")]
    Unknown,
    #[error("the PNG does not decode: {0}")]
    Png(#[from] png::DecodingError),
    #[error("the JPEG does not decode: {0}")]
    Jpeg(String),
    #[error("the image has no pixels")]
    Empty,
    #[error("the file cannot be read: {0}")]
    Io(#[from] std::io::Error),
    #[error("this system writes no image in that format")]
    Unwritable,
}

/// The largest side of a decoded image, which every GPU accepts as a texture.
pub const LARGEST: u32 = 4096;

/// The size to decode to, in pixels: the original, one that covers a box, or one that fits in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Size {
    Whole,
    Covering(u32, u32),
    Within(u32, u32),
}

impl Size {
    /// Returns the decoded size of a `width` by `height` image; it keeps the aspect ratio and never
    /// upscales.
    pub fn of(self, width: u32, height: u32) -> (u32, u32) {
        self.of_up_to(LARGEST, width, height)
    }

    fn of_up_to(self, largest: u32, width: u32, height: u32) -> (u32, u32) {
        let part = |to: u32, of: u32| f64::from(to) / f64::from(of);
        let scale = match self {
            Self::Whole => 1.0,
            Self::Covering(across, down) => part(across, width).max(part(down, height)),
            Self::Within(across, down) => part(across, width).min(part(down, height)),
        };
        let scale = scale.min(part(largest, width.max(height)));
        if scale >= 1.0 {
            return (width, height);
        }
        let side = |length: u32| ((f64::from(length) * scale).ceil() as u32).clamp(1, length);
        (side(width), side(height))
    }
}

/// A platform decoder; it receives a function from the original size to the decoded one.
pub type System = fn(&[u8], &dyn Fn(u32, u32) -> (u32, u32)) -> Option<Image>;

/// Decodes PNG and SVG, and delegates every other format to `system`.
pub fn decode(bytes: &[u8], size: Size, system: Option<System>) -> Result<Image, Error> {
    decode_up_to(LARGEST, bytes, size, system)
}

/// Decodes an image that no GPU has to take, which may have a side of any length.
pub fn decode_whole(bytes: &[u8], size: Size, system: Option<System>) -> Result<Image, Error> {
    decode_up_to(u32::MAX, bytes, size, system)
}

fn decode_up_to(
    largest: u32,
    bytes: &[u8],
    size: Size,
    system: Option<System>,
) -> Result<Image, Error> {
    if svg::is_svg(bytes) {
        return svg::decode(bytes, size);
    }
    let size = |width, height| size.of_up_to(largest, width, height);
    let (image, _) = read(bytes, &size, system)?;
    Ok(image)
}

fn read(
    bytes: &[u8],
    size: &dyn Fn(u32, u32) -> (u32, u32),
    system: Option<System>,
) -> Result<(Image, [u32; 2]), Error> {
    let (width, height, mut rgba) = match system {
        _ if bytes.starts_with(PNG) => decode_png(bytes)?,
        Some(system) => {
            let original = Cell::new([0; 2]);
            let made = system(bytes, &|width, height| {
                original.set([width, height]);
                size(width, height)
            });
            return Ok((made.ok_or(Error::Unknown)?, original.get()));
        }
        None => jpeg::decode(bytes)?,
    };
    premultiply(&mut rgba);
    let (to_width, to_height) = size(width, height);
    let pixels = if (to_width, to_height) == (width, height) {
        rgba
    } else {
        resize::shrink(&rgba, width, height, to_width, to_height)
    };
    let image = Image::new(to_width, to_height, pixels).ok_or(Error::Empty)?;
    Ok((image, [width, height]))
}

/// Encodes an image as a PNG file.
pub fn encode_png(image: &Image) -> Vec<u8> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, image.width(), image.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut rgba = image.pixels().to_vec();
    unpremultiply(&mut rgba);
    let mut writer = encoder.write_header().expect("an image with a size");
    let written = writer.write_image_data(&rgba);
    written.expect("as many pixels as its size says");
    drop(writer);
    file
}

fn decode_png(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), Error> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let size = reader.output_buffer_size().ok_or(Error::Empty)?;
    let mut buffer = vec![0; size];
    let frame = reader.next_frame(&mut buffer)?;
    buffer.truncate(frame.buffer_size());
    let rgba = match frame.color_type {
        png::ColorType::Rgba => buffer,
        png::ColorType::Rgb => expand(&buffer, 3, |texel| [texel[0], texel[1], texel[2], 255]),
        png::ColorType::GrayscaleAlpha => {
            expand(&buffer, 2, |texel| [texel[0], texel[0], texel[0], texel[1]])
        }
        png::ColorType::Grayscale => {
            expand(&buffer, 1, |texel| [texel[0], texel[0], texel[0], 255])
        }
        png::ColorType::Indexed => return Err(Error::Empty),
    };
    Ok((frame.width, frame.height, rgba))
}

fn expand(texels: &[u8], channels: usize, to_rgba: impl Fn(&[u8]) -> [u8; 4]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(texels.len() / channels * 4);
    for texel in texels.chunks_exact(channels) {
        rgba.extend_from_slice(&to_rgba(texel));
    }
    rgba
}

fn premultiply(rgba: &mut [u8]) {
    for texel in rgba.chunks_exact_mut(4) {
        let alpha = u16::from(texel[3]);
        if alpha == 255 {
            continue;
        }
        for channel in &mut texel[..3] {
            *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
}

fn unpremultiply(rgba: &mut [u8]) {
    for texel in rgba.chunks_exact_mut(4) {
        let alpha = u16::from(texel[3]);
        if alpha == 0 || alpha == 255 {
            continue;
        }
        for channel in &mut texel[..3] {
            let straight = (u16::from(*channel) * 255 + alpha / 2) / alpha;
            *channel = straight.min(255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    const JPEG: &[u8] = include_bytes!("../tests/fixtures/halves.jpg");

    fn png(width: u32, height: u32, color: png::ColorType, texels: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("a header");
        writer.write_image_data(texels).expect("the texels");
        writer.finish().expect("the end");
        bytes
    }

    fn texel(image: &Image, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * image.width() + x) * 4) as usize;
        image.pixels()[at..at + 4].try_into().expect("four bytes")
    }

    fn near(actual: [u8; 4], expected: [u8; 4], slack: u8) -> bool {
        actual
            .iter()
            .zip(expected)
            .all(|(a, e)| a.abs_diff(e) <= slack)
    }

    #[test]
    fn a_png_with_alpha_comes_out_premultiplied() {
        let bytes = png(
            2,
            1,
            png::ColorType::Rgba,
            &[255, 0, 0, 128, 0, 0, 255, 255],
        );

        let image = decode(&bytes, Size::Whole, None).expect("a PNG");

        assert_eq!((image.width(), image.height()), (2, 1));
        assert_eq!(texel(&image, 0, 0), [128, 0, 0, 128]);
        assert_eq!(texel(&image, 1, 0), [0, 0, 255, 255]);
    }

    #[test]
    fn an_encoded_image_decodes_to_the_same_pixels() {
        let every_alpha = (0..=255_u8).flat_map(|alpha| [alpha, alpha / 2, 0, alpha]);
        let image = Image::new(16, 16, every_alpha.collect::<Vec<u8>>()).expect("256 texels");
        let decoded = decode(&encode_png(&image), Size::Whole, None);
        assert_eq!(decoded.expect("a PNG"), image);
    }

    #[test]
    fn a_png_with_no_alpha_or_color_becomes_opaque_rgba() {
        let rgb = png(1, 1, png::ColorType::Rgb, &[10, 20, 30]);
        let gray = png(1, 1, png::ColorType::Grayscale, &[77]);

        assert_eq!(
            texel(&decode(&rgb, Size::Whole, None).expect("rgb"), 0, 0),
            [10, 20, 30, 255]
        );
        assert_eq!(
            texel(&decode(&gray, Size::Whole, None).expect("gray"), 0, 0),
            [77, 77, 77, 255]
        );
    }

    #[test]
    fn a_jpeg_decodes_to_its_colors() {
        let image = decode(JPEG, Size::Whole, None).expect("a JPEG");

        assert_eq!((image.width(), image.height()), (32, 16));
        assert!(
            near(texel(&image, 4, 8), [220, 30, 30, 255], 12),
            "{:?}",
            texel(&image, 4, 8)
        );
        assert!(
            near(texel(&image, 28, 8), [30, 30, 220, 255], 12),
            "{:?}",
            texel(&image, 28, 8)
        );
    }

    #[test]
    fn an_image_shrinks_to_the_smallest_size_that_covers_the_target() {
        let image = decode(JPEG, Size::Covering(8, 2), None).expect("a JPEG");

        assert_eq!(
            (image.width(), image.height()),
            (8, 4),
            "covers 8 across, keeps 2:1"
        );
        assert!(near(texel(&image, 0, 2), [220, 30, 30, 255], 16));
        assert!(near(texel(&image, 7, 2), [30, 30, 220, 255], 16));
    }

    #[test]
    fn an_image_that_goes_in_a_box_is_no_larger_than_it_takes() {
        assert_eq!(Size::Within(100, 1_000).of(400, 300), (100, 75));
        assert_eq!(Size::Covering(100, 1_000).of(400, 300), (400, 300));
        assert_eq!(Size::Within(16, 16).of(5_000, 2), (16, 1), "never none");
        assert_eq!(Size::Whole.of(4_000, 2), (4_000, 2));
    }

    #[test]
    fn no_side_is_made_longer_than_any_gpu_takes() {
        assert_eq!(Size::Whole.of(8_192, 1_000), (4_096, 500));
        assert_eq!(
            Size::Covering(4_096, 4_096).of(16_000, 4_000),
            (4_096, 1_024)
        );
        assert_eq!(Size::Within(9_000, 9_000).of(6_000, 6_000), (4_096, 4_096));
        let row = png(5_000, 1, png::ColorType::Grayscale, &[9; 5_000]);
        let widths = [decode, decode_whole].map(|decode| {
            let image = decode(&row, Size::Whole, None);
            image.expect("a PNG").width()
        });
        assert_eq!(widths, [4_096, 5_000], "but for one that none has to take");
    }

    #[test]
    fn the_system_reads_what_is_no_png_at_the_size_wanted() {
        let system: System = |bytes, size| {
            let (width, height) = size(80, 40);
            let texel = [bytes[0], 0, 0, 255];
            Image::new(width, height, texel.repeat((width * height) as usize))
        };
        let image = decode(b"raw", Size::Within(8, 8), Some(system)).expect("the system's");
        assert_eq!((image.width(), image.height()), (8, 4));
        assert_eq!(texel(&image, 7, 3), [b'r', 0, 0, 255]);

        let ours = png(1, 1, png::ColorType::Rgb, &[10, 20, 30]);
        let image = decode(&ours, Size::Whole, Some(system)).expect("a PNG");
        assert_eq!(texel(&image, 0, 0), [10, 20, 30, 255]);
        let blind: System = |_, _| None;
        let refused = decode(JPEG, Size::Whole, Some(blind));
        assert!(matches!(refused, Err(Error::Unknown)));
    }

    #[test]
    fn an_image_is_never_scaled_up() {
        let image = decode(JPEG, Size::Covering(400, 400), None).expect("a JPEG");

        assert_eq!((image.width(), image.height()), (32, 16));
    }

    #[test]
    fn other_data_is_not_an_image() {
        let whole = |bytes: &[u8]| decode(bytes, Size::Whole, None);
        assert!(matches!(whole(b"GIF89a"), Err(Error::Unknown)));
        assert!(whole(b"\x89PNG\r\n\x1a\nbroken").is_err());
    }

    #[test]
    fn a_damaged_file_is_an_image_or_an_error() {
        let texels: Vec<u8> = (0..24 * 16 * 4).map(|at| (at * 7) as u8).collect();
        let png = png(24, 16, png::ColorType::Rgba, &texels);
        for original in [&png, JPEG] {
            aratu_damage::read_damaged(original, |copy| {
                if let Ok(image) = decode(copy, Size::Within(12, 12), None) {
                    let size = image.width() * image.height() * 4;
                    assert_eq!(image.pixels().len(), size as usize);
                }
            });
        }
    }

    #[test]
    fn a_small_file_cannot_ask_for_all_the_memory() {
        let mut huge = png(1, 1, png::ColorType::Rgba, &[0; 4]);
        huge[16..24].copy_from_slice(&[0, 0, 0xff, 0xff, 0, 0, 0xff, 0xff]);
        let checksum = crc32(&huge[12..29]);
        huge[29..33].copy_from_slice(&checksum.to_be_bytes());
        assert!(decode(&huge, Size::Within(12, 12), None).is_err());
    }

    fn crc32(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0, |crc, byte| {
            (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
                crc >> 1 ^ if crc & 1 == 1 { 0xedb8_8320 } else { 0 }
            })
        })
    }

    #[test]
    fn the_decoder_reports_each_request_and_wakes_its_owner() {
        use std::sync::atomic::{AtomicU32, Ordering};

        let woken = Arc::new(AtomicU32::new(0));
        let counter = Arc::clone(&woken);
        let decoder = Decoder::new(2, None, std::convert::identity, move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        let bytes: Arc<[u8]> = Arc::from(JPEG);
        let colors = Form::Colors(Size::Covering(16, 8));
        let box_of_12 = Frame::new([12.0, 8.0], Fit::Cover);
        let coverage = Form::Coverage(box_of_12);
        let middle = Form::Middle(Middle::new(OwnSize::new(1.0, 2.0), [9.0; 2]));
        for (id, form) in (0..).zip([&colors, &middle, &coverage]) {
            decoder.submit(Request {
                id,
                source: Source::Bytes(Arc::clone(&bytes)),
                form: form.clone(),
                shading: Some(Arc::new(Shading::new(box_of_12, [4.0]))),
            });
        }
        decoder.submit(Request {
            id: 9,
            source: Source::File("/nonexistent/aratu.png".into()),
            form: colors,
            shading: None,
        });

        let mut results = Vec::new();
        while results.len() < 4 {
            results.extend(decoder.finished());
            std::thread::yield_now();
        }
        drop(decoder);

        results.sort_by_key(|result| result.id);
        let widths = results.iter().map(|result| match &result.made {
            Ok(Made::Colors(image)) => Some(image.width()),
            Ok(Made::Middle(_, points)) => Some(points[0] as u32),
            Ok(Made::Coverage(coverage)) => Some(coverage.size[0]),
            Err(_) => None,
        });
        assert!(widths.eq([Some(16), Some(16), Some(12), None]));
        assert!(
            results[..3]
                .iter()
                .all(|result| result.shades == results[0].shades)
        );
        assert_eq!((results[0].shades.len(), results[3].shades.len()), (1, 0));
        assert!(matches!(results[3].made, Err(Error::Io(_))));
        assert_eq!(woken.load(Ordering::SeqCst), 4);
    }
}
