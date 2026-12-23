//! Texels as images of Core Graphics, for the simulator: there Core Animation asks another process
//! about each layer that shows a surface.

use objc2_core_foundation::{CFData, CFRetained};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo, kCGColorSpaceSRGB,
};

#[derive(Clone, Copy)]
pub(crate) enum Order {
    Bgra,
    Rgba,
}

pub(crate) fn image_of(texels: &[u8], across: usize, order: Order) -> Option<CFRetained<CGImage>> {
    let row = across * 4;
    let provider = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(texels)))?;
    // SAFETY: the name is a Core Graphics constant.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let layout = match order {
        Order::Bgra => {
            CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0
        }
        Order::Rgba => CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0,
    };
    // SAFETY: the provider has whole rows of `across` texels in this layout, and no decode array
    // is needed.
    unsafe {
        CGImage::new(
            across,
            texels.len() / row,
            8,
            32,
            row,
            Some(&space),
            CGBitmapInfo(layout),
            Some(&provider),
            std::ptr::null(),
            true,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}
