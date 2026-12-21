//! Images as the system's decoder reads them: JPEG, HEIF, WebP and whatever else it knows.

use std::ptr::NonNull;
use std::sync::Arc;

use aratu_scene::Image;
use ndk_sys::{
    ADataSpace, AImageDecoder, AImageDecoder_createFromBuffer, AImageDecoder_decodeImage,
    AImageDecoder_delete, AImageDecoder_getHeaderInfo, AImageDecoder_getMinimumStride,
    AImageDecoder_setAndroidBitmapFormat, AImageDecoder_setDataSpace, AImageDecoder_setTargetSize,
    AImageDecoderHeaderInfo_getHeight, AImageDecoderHeaderInfo_getWidth,
    ANDROID_IMAGE_DECODER_SUCCESS, AndroidBitmapFormat,
};

/// A decoder of the system's, which it deletes when it is dropped.
struct Decoder(NonNull<AImageDecoder>);

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: the decoder was made by the system, and nothing uses it after this.
        unsafe { AImageDecoder_delete(self.0.as_ptr()) };
    }
}

fn done(result: i32) -> Option<()> {
    (result == ANDROID_IMAGE_DECODER_SUCCESS).then_some(())
}

/// Decodes an image upright and in sRGB, as large as `size` answers to how large it is.
pub fn decode(bytes: &[u8], size: &dyn Fn(u32, u32) -> (u32, u32)) -> Option<Image> {
    let mut made = std::ptr::null_mut();
    // SAFETY: the bytes outlive the decoder, which is dropped here, and `made` takes its pointer.
    done(unsafe { AImageDecoder_createFromBuffer(bytes.as_ptr().cast(), bytes.len(), &mut made) })?;
    let decoder = Decoder(NonNull::new(made)?);
    let at = decoder.0.as_ptr();
    // SAFETY: the decoder is alive, and so is the header it owns while it is read.
    let (width, height) = unsafe {
        let header = AImageDecoder_getHeaderInfo(at);
        (
            AImageDecoderHeaderInfo_getWidth(header),
            AImageDecoderHeaderInfo_getHeight(header),
        )
    };
    let (across, down) = size(width.try_into().ok()?, height.try_into().ok()?);
    let (across, down) = (i32::try_from(across).ok()?, i32::try_from(down).ok()?);
    let format = AndroidBitmapFormat::ANDROID_BITMAP_FORMAT_RGBA_8888.0 as i32;
    // SAFETY: the decoder is alive, and each setting is one it takes.
    unsafe {
        done(AImageDecoder_setAndroidBitmapFormat(at, format))?;
        done(AImageDecoder_setDataSpace(
            at,
            ADataSpace::ADATASPACE_SRGB.0,
        ))?;
        if (across, down) != (width, height) {
            done(AImageDecoder_setTargetSize(at, across, down))?;
        }
    }
    // SAFETY: the decoder is alive.
    let stride = unsafe { AImageDecoder_getMinimumStride(at) };
    let row = usize::try_from(across).ok()? * 4;
    if stride != row {
        return None;
    }
    let bytes = row.checked_mul(usize::try_from(down).ok()?)?;
    let mut texels: Arc<[u8]> = std::iter::repeat_n(0, bytes).collect();
    let into = Arc::get_mut(&mut texels)?;
    // SAFETY: `into` holds `down` rows of `stride` bytes, the size passed, and nothing else has it.
    done(unsafe { AImageDecoder_decodeImage(at, into.as_mut_ptr().cast(), stride, bytes) })?;
    Image::new(across.unsigned_abs(), down.unsigned_abs(), texels)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALVES: &[u8] = include_bytes!("../../aratu-image/tests/fixtures/halves.jpg");
    const TURNED: &[u8] = include_bytes!("../../aratu-image/tests/fixtures/turned.jpg");
    const WIDE: &[u8] = include_bytes!("../../aratu-image/tests/fixtures/wide.jpg");
    const RED: [u8; 4] = [220, 30, 30, 255];
    const BLUE: [u8; 4] = [30, 30, 220, 255];

    fn near(image: &Image, [x, y]: [u32; 2], expected: [u8; 4], slack: u8) -> bool {
        let at = ((y * image.width() + x) * 4) as usize;
        let texel = &image.pixels()[at..at + 4];
        let mut channels = texel.iter().zip(expected);
        channels.all(|(channel, expected)| channel.abs_diff(expected) <= slack)
    }

    #[test]
    fn a_jpeg_comes_out_in_its_colors_at_the_size_wanted() {
        let image = decode(HALVES, &|width, height| (width, height)).expect("a JPEG");
        assert_eq!((image.width(), image.height()), (32, 16));
        assert!(near(&image, [4, 8], RED, 12) && near(&image, [28, 8], BLUE, 12));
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
    fn what_is_no_image_is_refused() {
        assert!(decode(b"no image", &|width, height| (width, height)).is_none());
        assert!(decode(&HALVES[..40], &|width, height| (width, height)).is_none());
    }
}
