//! Image decoding with Image I/O: JPEG, HEIC, WebP and the other formats of the system.

use std::ptr::NonNull;

use aratu_scene::Image;
use objc2_core_foundation::{
    CFBoolean, CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGFloat, CGPoint,
    CGRect, CGSize,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBlendMode, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo, CGInterpolationQuality, kCGColorSpaceSRGB,
};

// Orientations from this one on swap rows and columns.
const FIRST_ROTATED_ORIENTATION: i64 = 5;

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    fn CGImageSourceCreateWithData(
        data: &CFData,
        options: *const CFDictionary,
    ) -> Option<NonNull<CFType>>;
    fn CGImageSourceCopyPropertiesAtIndex(
        source: &CFType,
        index: usize,
        options: *const CFDictionary,
    ) -> Option<NonNull<CFDictionary<CFString, CFType>>>;
    fn CGImageSourceCreateThumbnailAtIndex(
        source: &CFType,
        index: usize,
        options: &CFDictionary<CFString, CFType>,
    ) -> Option<NonNull<CGImage>>;
    static kCGImagePropertyPixelWidth: &'static CFString;
    static kCGImagePropertyPixelHeight: &'static CFString;
    static kCGImagePropertyOrientation: &'static CFString;
    static kCGImageSourceCreateThumbnailFromImageAlways: &'static CFString;
    static kCGImageSourceCreateThumbnailWithTransform: &'static CFString;
    static kCGImageSourceShouldCacheImmediately: &'static CFString;
    static kCGImageSourceThumbnailMaxPixelSize: &'static CFString;
}

/// Decodes an image upright in sRGB; `size` maps its original size to the one to decode to.
pub fn decode(bytes: &[u8], size: &dyn Fn(u32, u32) -> (u32, u32)) -> Option<Image> {
    let data = CFData::from_bytes(bytes);
    // SAFETY: the data is valid for the call, which keeps it, and no options are passed.
    let source = unsafe { CGImageSourceCreateWithData(&data, std::ptr::null()) }?;
    // SAFETY: an Image I/O `Create` function returns its result retained once.
    let source = unsafe { CFRetained::from_raw(source) };
    let (width, height) = upright_size(&source)?;
    let (across, down) = size(width, height);
    convert_to_srgb(&*create_thumbnail(&source, across.max(down))?)
}

fn upright_size(source: &CFType) -> Option<(u32, u32)> {
    // SAFETY: the source is one Image I/O made, and no options are passed.
    let properties = unsafe { CGImageSourceCopyPropertiesAtIndex(source, 0, std::ptr::null()) }?;
    // SAFETY: an Image I/O `Copy` function returns its result retained once.
    let properties = unsafe { CFRetained::from_raw(properties) };
    let number = |key| properties.get(key)?.downcast_ref::<CFNumber>()?.as_i64();
    // SAFETY: the keys are constants of the framework.
    let (width, height, orientation) = unsafe {
        (
            number(kCGImagePropertyPixelWidth)?,
            number(kCGImagePropertyPixelHeight)?,
            number(kCGImagePropertyOrientation).unwrap_or(1),
        )
    };
    let (width, height) = (width.try_into().ok()?, height.try_into().ok()?);
    if orientation >= FIRST_ROTATED_ORIENTATION {
        Some((height, width))
    } else {
        Some((width, height))
    }
}

fn create_thumbnail(source: &CFType, longer: u32) -> Option<CFRetained<CGImage>> {
    let (yes, longer) = (CFBoolean::new(true), CFNumber::new_i64(longer.into()));
    // SAFETY: the keys are constants of the framework.
    let keys = unsafe {
        [
            kCGImageSourceCreateThumbnailFromImageAlways,
            kCGImageSourceCreateThumbnailWithTransform,
            kCGImageSourceShouldCacheImmediately,
            kCGImageSourceThumbnailMaxPixelSize,
        ]
    };
    let options = CFDictionary::<CFString, CFType>::from_slices(&keys, &[yes, yes, yes, &longer]);
    // SAFETY: the source is one Image I/O made, and each option has a value of its type.
    let image = unsafe { CGImageSourceCreateThumbnailAtIndex(source, 0, &options) }?;
    // SAFETY: an Image I/O `Create` function returns its result retained once.
    Some(unsafe { CFRetained::from_raw(image) })
}

fn convert_to_srgb(image: &CGImage) -> Option<Image> {
    let (columns, rows) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    let bytes = columns.checked_mul(rows)?.checked_mul(4)?;
    let mut texels = vec![0_u8; bytes];
    // SAFETY: the name is a Core Graphics constant.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let layout = CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0;
    // SAFETY: `texels` has room for `rows * columns` texels and outlives the context.
    let context = unsafe {
        CGBitmapContextCreate(
            texels.as_mut_ptr().cast(),
            columns,
            rows,
            8,
            columns * 4,
            Some(&space),
            layout,
        )
    }?;
    CGContext::set_blend_mode(Some(&context), CGBlendMode::Copy);
    CGContext::set_interpolation_quality(Some(&context), CGInterpolationQuality::None);
    let size = CGSize::new(columns as CGFloat, rows as CGFloat);
    let whole = CGRect::new(CGPoint::ZERO, size);
    CGContext::draw_image(Some(&context), whole, Some(image));
    drop(context);
    Image::new(columns.try_into().ok()?, rows.try_into().ok()?, texels)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALVES: &[u8] = include_bytes!("../../aratu-image/tests/fixtures/halves.jpg");
    const TURNED: &[u8] = include_bytes!("../../aratu-image/tests/fixtures/turned.jpg");
    const HEIC: &[u8] = include_bytes!("../../aratu-image/tests/fixtures/halves.heic");
    const WIDE: &[u8] = include_bytes!("../../aratu-image/tests/fixtures/wide.jpg");
    // Frames that `aratu-image` cuts out of files that move.
    const CUT_GIF: &[u8] = include_bytes!("../../aratu-image/tests/fixtures/cut.gif");
    const CUT_WEBP: &[u8] = include_bytes!("../../aratu-image/tests/fixtures/cut.webp");
    const CLEAR_AROUND: &[u8] = include_bytes!("../../aratu-image/tests/fixtures/cut-clear.webp");
    const RED: [u8; 4] = [220, 30, 30, 255];
    const BLUE: [u8; 4] = [30, 30, 220, 255];

    fn near(image: &Image, [x, y]: [u32; 2], expected: [u8; 4], slack: u8) -> bool {
        let at = ((y * image.width() + x) * 4) as usize;
        let texel = &image.pixels()[at..at + 4];
        let mut channels = texel.iter().zip(expected);
        channels.all(|(channel, expected)| channel.abs_diff(expected) <= slack)
    }

    #[test]
    fn a_jpeg_and_a_heic_come_out_in_their_colors() {
        for bytes in [HALVES, HEIC] {
            let image = decode(bytes, &|width, height| (width, height)).expect("an image");
            assert_eq!((image.width(), image.height()), (32, 16));
            assert!(near(&image, [4, 8], RED, 12) && near(&image, [28, 8], BLUE, 12));
        }
    }

    #[test]
    fn an_image_is_made_at_the_size_wanted() {
        let image = decode(HALVES, &|width, height| (width / 4, height / 4)).expect("a JPEG");
        assert_eq!((image.width(), image.height()), (8, 4));
        assert!(near(&image, [1, 2], RED, 16) && near(&image, [6, 2], BLUE, 16));
    }

    #[test]
    fn a_photo_taken_on_its_side_is_upright() {
        let upright = std::cell::Cell::new((0, 0));
        let image = decode(TURNED, &|width, height| {
            upright.set((width, height));
            (width, height)
        });
        let image = image.expect("a JPEG");
        assert_eq!(upright.get(), (16, 32));
        assert_eq!((image.width(), image.height()), (16, 32));
        assert!(near(&image, [8, 4], RED, 12) && near(&image, [8, 28], BLUE, 12));
    }

    #[test]
    fn colors_of_a_wider_gamut_are_told_in_srgb() {
        let image = decode(WIDE, &|width, height| (width, height)).expect("a JPEG");
        assert!(near(&image, [8, 8], [193, 95, 98, 255], 3));
    }

    #[test]
    fn a_frame_cut_out_of_a_file_that_moves_is_read() {
        for still in [CUT_GIF, CUT_WEBP] {
            let image = decode(still, &|width, height| (width, height)).expect("a still file");
            assert_eq!((image.width(), image.height()), (4, 4));
            assert!(near(&image, [3, 3], BLUE, 2));
        }
        let image = decode(CLEAR_AROUND, &|width, height| (width, height)).expect("a still file");
        assert_eq!((image.width(), image.height()), (7, 7));
        assert!(near(&image, [0, 0], [0; 4], 0) && near(&image, [3, 3], BLUE, 12));
    }

    #[test]
    fn what_is_no_image_is_refused() {
        assert!(decode(b"no image", &|width, height| (width, height)).is_none());
        assert!(decode(&HALVES[..40], &|width, height| (width, height)).is_none());
    }
}
