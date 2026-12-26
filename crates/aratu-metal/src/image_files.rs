//! Images written with Image I/O, as JPEG and as HEIC.

use std::ptr::NonNull;

use aratu_scene::Image;
use objc2_core_foundation::{
    CFData, CFDictionary, CFMutableData, CFNumber, CFRetained, CFString, CFType,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo, kCGColorSpaceSRGB,
};

const BEST: f64 = 100.0;

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    fn CGImageDestinationCreateWithData(
        data: &CFMutableData,
        kind: &CFString,
        count: usize,
        options: *const CFDictionary,
    ) -> Option<NonNull<CFType>>;
    fn CGImageDestinationAddImage(
        destination: &CFType,
        image: &CGImage,
        properties: &CFDictionary<CFString, CFType>,
    );
    fn CGImageDestinationFinalize(destination: &CFType) -> bool;
    static kCGImageDestinationLossyCompressionQuality: &'static CFString;
}

/// Encodes an image as a JPEG, with a quality from 0 to 100. It has no clear parts: what is under
/// them is told by their color.
pub fn encode_jpeg(image: &Image, quality: u8) -> Option<Vec<u8>> {
    encode(
        image,
        "public.jpeg",
        CGImageAlphaInfo::NoneSkipLast,
        quality,
    )
}

/// Encodes an image as a HEIC, with a quality from 0 to 100.
pub fn encode_heic(image: &Image, quality: u8) -> Option<Vec<u8>> {
    encode(
        image,
        "public.heic",
        CGImageAlphaInfo::PremultipliedLast,
        quality,
    )
}

fn encode(image: &Image, kind: &str, alpha: CGImageAlphaInfo, quality: u8) -> Option<Vec<u8>> {
    let image = to_native(image, alpha)?;
    let file = CFMutableData::new(None, 0)?;
    // SAFETY: the data can grow, the kind is an identifier of a type, and there are no options.
    let destination = unsafe {
        CGImageDestinationCreateWithData(&file, &CFString::from_str(kind), 1, std::ptr::null())
    }?;
    // SAFETY: an Image I/O `Create` function returns its result retained once.
    let destination = unsafe { CFRetained::from_raw(destination) };
    let quality = CFNumber::new_f64(f64::from(quality) / BEST);
    // SAFETY: the key is a constant of the framework, and its value is a number.
    let is_written = unsafe {
        let keys = [kCGImageDestinationLossyCompressionQuality];
        let properties = CFDictionary::<CFString, CFType>::from_slices(&keys, &[&quality]);
        CGImageDestinationAddImage(&destination, &image, &properties);
        CGImageDestinationFinalize(&destination)
    };
    let file: &CFData = &file;
    is_written.then(|| file.to_vec())
}

fn to_native(image: &Image, alpha: CGImageAlphaInfo) -> Option<CFRetained<CGImage>> {
    let mut texels = image.pixels().into_owned();
    // SAFETY: the name is a Core Graphics constant.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let [columns, rows] = [image.width() as usize, image.height() as usize];
    // SAFETY: `texels` has room for `rows * columns` texels and outlives the context.
    let context = unsafe {
        CGBitmapContextCreate(
            texels.as_mut_ptr().cast(),
            columns,
            rows,
            8,
            columns * 4,
            Some(&space),
            alpha.0 | CGImageByteOrderInfo::Order32Big.0,
        )
    }?;
    CGBitmapContextCreateImage(Some(&context))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::images::decode;

    fn halves() -> Image {
        let row = [[220, 30, 30, 255].repeat(16), [30, 30, 220, 255].repeat(16)].concat();
        Image::new(32, 16, row.repeat(16)).expect("a small image")
    }

    // Away from where the two colors meet, which these formats blur.
    fn largest_change(one: &Image, other: &Image) -> u8 {
        let places = [4, 28].map(|x| (8 * 32 + x) * 4);
        let pixels = [one, other].map(Image::pixels);
        let channels = places.iter().flat_map(|place| *place..*place + 4);
        let changes = channels.map(|at| pixels[0][at].abs_diff(pixels[1][at]));
        changes.max().expect("two pixels")
    }

    #[test]
    fn what_is_written_is_read_back_as_it_was() {
        let encoders = [
            encode_jpeg as fn(&Image, u8) -> Option<Vec<u8>>,
            encode_heic,
        ];
        for encode in encoders {
            let file = encode(&halves(), 95).expect("a file");
            let read = decode(&file, &|width, height| (width, height)).expect("an image");
            assert_eq!((read.width(), read.height()), (32, 16));
            let change = largest_change(&read, &halves());
            assert!(change < 12, "{change}");
        }
    }

    #[test]
    fn less_quality_makes_a_smaller_file() {
        let noise = (0..64 * 64_u32).flat_map(|at| {
            let level = (at.wrapping_mul(2_654_435_761) >> 24) as u8;
            [level, level / 2, 255 - level, 255]
        });
        let noise = Image::new(64, 64, noise.collect::<Vec<u8>>()).expect("an image");
        let sizes =
            [10, 60, 100].map(|quality| encode_jpeg(&noise, quality).expect("a file").len());
        assert!(sizes[0] < sizes[1] && sizes[1] < sizes[2], "{sizes:?}");
    }
}
