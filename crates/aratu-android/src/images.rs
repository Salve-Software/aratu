//! Images decoded by the system: JPEG, HEIF, WebP and the other formats it supports. It writes JPEG.

use std::ffi::c_void;
use std::ptr::NonNull;

use aratu_scene::Image;
use jni::Env;
use jni::objects::JObject;
use ndk_sys::{
    ADataSpace, AImageDecoder, AImageDecoder_createFromBuffer, AImageDecoder_decodeImage,
    AImageDecoder_delete, AImageDecoder_getHeaderInfo, AImageDecoder_getMinimumStride,
    AImageDecoder_setAndroidBitmapFormat, AImageDecoder_setDataSpace, AImageDecoder_setTargetSize,
    AImageDecoderHeaderInfo_getHeight, AImageDecoderHeaderInfo_getWidth,
    ANDROID_BITMAP_FLAGS_ALPHA_OPAQUE, ANDROID_BITMAP_RESULT_SUCCESS,
    ANDROID_IMAGE_DECODER_SUCCESS, AndroidBitmap_compress, AndroidBitmap_getInfo,
    AndroidBitmap_lockPixels, AndroidBitmap_unlockPixels, AndroidBitmapCompressFormat,
    AndroidBitmapFormat, AndroidBitmapInfo,
};

const JPEG: i32 = AndroidBitmapCompressFormat::ANDROID_BITMAP_COMPRESS_FORMAT_JPEG.0 as i32;
const RGBA: i32 = AndroidBitmapFormat::ANDROID_BITMAP_FORMAT_RGBA_8888.0 as i32;
const SRGB: i32 = ADataSpace::ADATASPACE_SRGB.0;
const BYTES_PER_PIXEL: usize = 4;

/// Decodes an image upright and in sRGB. `size` maps its original size to the size to decode.
pub fn decode(bytes: &[u8], size: &dyn Fn(u32, u32) -> (u32, u32)) -> Option<Image> {
    let decoder = Decoder::new(bytes)?;
    let (width, height) = decoder.size();
    let (target_width, target_height) = size(width.try_into().ok()?, height.try_into().ok()?);
    let target = (
        i32::try_from(target_width).ok()?,
        i32::try_from(target_height).ok()?,
    );
    decoder.set_format()?;
    if target != (width, height) {
        decoder.set_target_size(target)?;
    }
    let stride = usize::try_from(target_width).ok()? * BYTES_PER_PIXEL;
    let pixels = decoder.decode(stride, usize::try_from(target_height).ok()?)?;
    Image::new(target_width, target_height, pixels)
}

/// Encodes an image as a JPEG, with a quality from 0 to 100. It has no clear parts: what is under
/// them is told by their color.
pub fn encode_jpeg(image: &Image, quality: u8) -> Option<Vec<u8>> {
    let info = AndroidBitmapInfo {
        width: image.width(),
        height: image.height(),
        stride: image.width() * BYTES_PER_PIXEL as u32,
        format: RGBA,
        flags: ANDROID_BITMAP_FLAGS_ALPHA_OPAQUE,
    };
    let pixels = image.pixels();
    let mut file = Vec::<u8>::new();
    // SAFETY: the pixels are as many as `info` says, and `file` outlives the call that adds to it.
    let result = unsafe {
        AndroidBitmap_compress(
            &raw const info,
            SRGB,
            pixels.as_ptr().cast(),
            JPEG,
            i32::from(quality.min(100)),
            (&raw mut file).cast(),
            Some(add_to_file),
        )
    };
    (result == ANDROID_BITMAP_RESULT_SUCCESS).then_some(file)
}

unsafe extern "C" fn add_to_file(file: *mut c_void, bytes: *const c_void, length: usize) -> bool {
    // SAFETY: `file` is the vector that `encode_jpeg` gave, and there are as many bytes as it is told.
    unsafe {
        let bytes = std::slice::from_raw_parts(bytes.cast::<u8>(), length);
        (*file.cast::<Vec<u8>>()).extend_from_slice(bytes);
    }
    true
}

/// Writes an image into a `Bitmap` of Java, which is as large and has four bytes for each pixel. Returns `None` for
/// another one.
pub fn write_to_bitmap(env: &Env, bitmap: &JObject, image: &Image) -> Option<()> {
    let (env, bitmap) = (env.get_raw().cast(), bitmap.as_raw().cast());
    let mut info = AndroidBitmapInfo {
        width: 0,
        height: 0,
        stride: 0,
        format: 0,
        flags: 0,
    };
    let (shown, mut pixels) = (image.pixels(), std::ptr::null_mut());
    let is_done = |result| (result == ANDROID_BITMAP_RESULT_SUCCESS).then_some(());
    let row = image.width() as usize * BYTES_PER_PIXEL;
    // SAFETY: Java has the bitmap for as long as this call, and nobody else writes it before the pixels are let go.
    unsafe {
        is_done(AndroidBitmap_getInfo(env, bitmap, &raw mut info))?;
        let size = [image.width(), image.height()];
        if [info.width, info.height] != size || info.format != RGBA {
            return None;
        }
        is_done(AndroidBitmap_lockPixels(env, bitmap, &raw mut pixels))?;
        for (y, from) in shown.chunks_exact(row).enumerate() {
            let to = pixels.cast::<u8>().add(y * info.stride as usize);
            to.copy_from_nonoverlapping(from.as_ptr(), row);
        }
        is_done(AndroidBitmap_unlockPixels(env, bitmap))
    }
}

struct Decoder<'a> {
    decoder: NonNull<AImageDecoder>,
    _bytes: &'a [u8],
}

fn check(result: i32) -> Option<()> {
    (result == ANDROID_IMAGE_DECODER_SUCCESS).then_some(())
}

impl<'a> Decoder<'a> {
    fn new(bytes: &'a [u8]) -> Option<Self> {
        let mut decoder = std::ptr::null_mut();
        // SAFETY: `Self` keeps the bytes borrowed for as long as the decoder exists.
        check(unsafe {
            AImageDecoder_createFromBuffer(bytes.as_ptr().cast(), bytes.len(), &raw mut decoder)
        })?;
        Some(Self {
            decoder: NonNull::new(decoder)?,
            _bytes: bytes,
        })
    }

    fn size(&self) -> (i32, i32) {
        // SAFETY: the decoder is alive, and owns the header.
        unsafe {
            let header = AImageDecoder_getHeaderInfo(self.decoder.as_ptr());
            (
                AImageDecoderHeaderInfo_getWidth(header),
                AImageDecoderHeaderInfo_getHeight(header),
            )
        }
    }

    fn set_format(&self) -> Option<()> {
        let decoder = self.decoder.as_ptr();
        // SAFETY: the decoder is alive.
        unsafe {
            check(AImageDecoder_setAndroidBitmapFormat(decoder, RGBA))?;
            check(AImageDecoder_setDataSpace(decoder, SRGB))
        }
    }

    fn set_target_size(&self, (width, height): (i32, i32)) -> Option<()> {
        // SAFETY: the decoder is alive.
        check(unsafe { AImageDecoder_setTargetSize(self.decoder.as_ptr(), width, height) })
    }

    fn decode(&self, stride: usize, rows: usize) -> Option<Vec<u8>> {
        let decoder = self.decoder.as_ptr();
        // SAFETY: the decoder is alive.
        if unsafe { AImageDecoder_getMinimumStride(decoder) } != stride {
            return None;
        }
        let length = stride.checked_mul(rows)?;
        let mut pixels = vec![0_u8; length];
        let buffer = pixels.as_mut_ptr().cast();
        // SAFETY: the decoder is alive, and `buffer` is valid for writes of `length` bytes.
        check(unsafe { AImageDecoder_decodeImage(decoder, buffer, stride, length) })?;
        Some(pixels)
    }
}

impl Drop for Decoder<'_> {
    fn drop(&mut self) {
        // SAFETY: this is the only reference to the decoder.
        unsafe { AImageDecoder_delete(self.decoder.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALVES: &[u8] = include_bytes!("../../aratu-image/tests/fixtures/halves.jpg");
    const ROTATED: &[u8] = include_bytes!("../../aratu-image/tests/fixtures/turned.jpg");
    const WIDE: &[u8] = include_bytes!("../../aratu-image/tests/fixtures/wide.jpg");
    // Frames that `aratu-image` cuts out of files that move.
    const CUT_GIF: &[u8] = include_bytes!("../../aratu-image/tests/fixtures/cut.gif");
    const CUT_WEBP: &[u8] = include_bytes!("../../aratu-image/tests/fixtures/cut.webp");
    const CLEAR_AROUND: &[u8] = include_bytes!("../../aratu-image/tests/fixtures/cut-clear.webp");
    const RED: [u8; 4] = [220, 30, 30, 255];
    const BLUE: [u8; 4] = [30, 30, 220, 255];

    fn is_near(image: &Image, [x, y]: [u32; 2], expected: [u8; 4], tolerance: u8) -> bool {
        let start = ((y * image.width() + x) * 4) as usize;
        let pixel = &image.pixels()[start..start + 4];
        let mut channels = pixel.iter().zip(expected);
        channels.all(|(channel, expected)| channel.abs_diff(expected) <= tolerance)
    }

    #[test]
    fn a_jpeg_is_decoded_at_the_requested_size() {
        let image = decode(HALVES, &|width, height| (width, height)).expect("a JPEG");
        assert_eq!((image.width(), image.height()), (32, 16));
        assert!(is_near(&image, [4, 8], RED, 12) && is_near(&image, [28, 8], BLUE, 12));
        let image = decode(HALVES, &|width, height| (width / 4, height / 4)).expect("a JPEG");
        assert_eq!((image.width(), image.height()), (8, 4));
        assert!(is_near(&image, [1, 2], RED, 16) && is_near(&image, [6, 2], BLUE, 16));
    }

    #[test]
    fn a_rotated_photo_is_decoded_upright() {
        let original = std::cell::Cell::new((0, 0));
        let image = decode(ROTATED, &|width, height| {
            original.set((width, height));
            (width, height)
        });
        let image = image.expect("a JPEG");
        assert_eq!(original.get(), (16, 32));
        assert_eq!((image.width(), image.height()), (16, 32));
        assert!(is_near(&image, [8, 4], RED, 12) && is_near(&image, [8, 28], BLUE, 12));
    }

    #[test]
    fn wide_gamut_colors_are_converted_to_srgb() {
        let image = decode(WIDE, &|width, height| (width, height)).expect("a JPEG");
        assert!(is_near(&image, [8, 8], [193, 95, 98, 255], 3));
    }

    #[test]
    fn a_written_jpeg_is_read_back_as_it_was() {
        let row = [RED.repeat(16), BLUE.repeat(16)].concat();
        let image = Image::new(32, 16, row.repeat(16)).expect("a small image");
        let [small, large] = [10, 95].map(|quality| encode_jpeg(&image, quality).expect("a file"));
        assert!(small.len() < large.len());
        let read = decode(&large, &|width, height| (width, height)).expect("a JPEG");
        assert_eq!((read.width(), read.height()), (32, 16));
        assert!(is_near(&read, [4, 8], RED, 12) && is_near(&read, [28, 8], BLUE, 12));
    }

    #[test]
    fn a_frame_cut_out_of_a_file_that_moves_is_read() {
        for still in [CUT_GIF, CUT_WEBP] {
            let image = decode(still, &|width, height| (width, height)).expect("a still file");
            assert_eq!((image.width(), image.height()), (4, 4));
            assert!(is_near(&image, [3, 3], BLUE, 2));
        }
        let image = decode(CLEAR_AROUND, &|width, height| (width, height)).expect("a still file");
        assert_eq!((image.width(), image.height()), (7, 7));
        assert!(is_near(&image, [0, 0], [0; 4], 0) && is_near(&image, [3, 3], BLUE, 12));
    }

    #[test]
    fn invalid_images_are_rejected() {
        assert!(decode(b"no image", &|width, height| (width, height)).is_none());
        assert!(decode(&HALVES[..40], &|width, height| (width, height)).is_none());
    }
}
