//! Texels as images of Core Graphics, for the simulator: there Core Animation asks another process
//! about each layer that shows a surface.

use std::ffi::c_void;
use std::ptr::NonNull;

use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo, kCGColorSpaceSRGB,
};

#[derive(Clone, Copy)]
pub(crate) enum Order {
    Bgra,
    Rgba,
}

fn provider_of(texels: Vec<u8>) -> Option<CFRetained<CGDataProvider>> {
    unsafe extern "C-unwind" fn release(texels: *mut c_void, _: NonNull<c_void>, _: usize) {
        // SAFETY: `provider_of` leaked this box, and the provider releases it once.
        drop(unsafe { Box::from_raw(texels.cast::<Vec<u8>>()) });
    }
    let (start, length) = (texels.as_ptr().cast(), texels.len());
    let owner = Box::into_raw(Box::new(texels)).cast();
    // SAFETY: the bytes stay where they are until `release` frees their owner.
    unsafe { CGDataProvider::with_data(owner, start, length, Some(release)) }
}

pub(crate) fn image_of(
    texels: Vec<u8>,
    [across, down]: [usize; 2],
    order: Order,
) -> Option<CFRetained<CGImage>> {
    let row = across * 4;
    assert_eq!(texels.len(), row * down);
    let provider = provider_of(texels)?;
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
            down,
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
