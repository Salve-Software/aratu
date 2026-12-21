//! JPEG, where the system has no decoder of its own for us to call.

use crate::Error;

/// Reads nothing: the system's decoder is asked for all that is no PNG.
#[cfg(all(not(test), any(target_vendor = "apple", target_os = "android")))]
pub(crate) fn decode(_: &[u8]) -> Result<(u32, u32, Vec<u8>), Error> {
    Err(Error::Unknown)
}

#[cfg(any(test, not(any(target_vendor = "apple", target_os = "android"))))]
pub(crate) fn decode(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), Error> {
    use zune_jpeg::JpegDecoder;
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;

    if !bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Err(Error::Unknown);
    }
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = JpegDecoder::new_with_options(std::io::Cursor::new(bytes), options);
    let pixels = decoder
        .decode()
        .map_err(|error| Error::Jpeg(format!("{error:?}")))?;
    let info = decoder.info().ok_or(Error::Empty)?;
    Ok((u32::from(info.width), u32::from(info.height), pixels))
}
