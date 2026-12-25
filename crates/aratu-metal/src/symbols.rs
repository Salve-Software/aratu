//! The icons of the system, SF Symbols, which UIKit and AppKit draw.

use aratu_fonts::PlaceSymbol;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, CGImageByteOrderInfo,
    kCGColorSpaceSRGB,
};
use objc2_foundation::NSString;

const MAX_SIDE: f32 = 1024.0;

pub(crate) fn draw_symbol(
    name: &str,
    weight: u16,
    font_size: f32,
    place: PlaceSymbol<'_>,
) -> Option<Vec<u8>> {
    let (image, size) = symbol_beside(name, weight, font_size)?;
    let (room, ends) = place(size.map(|side| side.max(1.0)));
    let room = room.map(|side| side as usize);
    let mut texels = vec![0_u8; room[0] * room[1] * 4];
    let context = context_over(&mut texels, room)?;
    draw_image(&image, rect_between(ends), &context);
    drop(context);
    Some(texels.chunks_exact(4).map(|texel| texel[3]).collect())
}

pub(crate) fn measure_symbol(name: &str, weight: u16, font_size: f32) -> Option<[f32; 2]> {
    symbol_beside(name, weight, font_size).map(|(_, size)| size)
}

fn symbol_beside(
    name: &str,
    weight: u16,
    font_size: f32,
) -> Option<(Retained<AnyObject>, [f32; 2])> {
    if !(1.0..=MAX_SIDE).contains(&font_size) {
        return None;
    }
    let image = find_symbol(name, weight, font_size)?;
    // SAFETY: both kinds of image tell their size, in points.
    let size: CGSize = unsafe { msg_send![&*image, size] };
    Some((image, [size.width, size.height].map(|side| side as f32)))
}

fn rect_between(ends: [[f32; 2]; 2]) -> CGRect {
    let [low, high] = ends.map(|corner| corner.map(f64::from));
    CGRect {
        origin: CGPoint {
            x: low[0],
            y: low[1],
        },
        size: CGSize {
            width: high[0] - low[0],
            height: high[1] - low[1],
        },
    }
}

fn context_over(texels: &mut [u8], [width, height]: [usize; 2]) -> Option<CFRetained<CGContext>> {
    // SAFETY: the name is a Core Graphics constant.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let layout = CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0;
    // SAFETY: `texels` has room for as many rows and columns, and the caller drops the context first.
    unsafe {
        CGBitmapContextCreate(
            texels.as_mut_ptr().cast(),
            width,
            height,
            8,
            width * 4,
            Some(&space),
            layout,
        )
    }
}

fn step_of(weight: u16) -> usize {
    ((usize::from(weight) + 50) / 100).clamp(1, 9)
}

#[cfg(target_os = "macos")]
fn find_symbol(name: &str, weight: u16, side: f32) -> Option<Retained<AnyObject>> {
    let name = NSString::from_str(name);
    let weight = crate::fonts::TRAIT_WEIGHTS[step_of(weight) - 1];
    // SAFETY: the messages have the types that AppKit declares, and what may be nil is an option.
    unsafe {
        let image: Option<Retained<AnyObject>> = msg_send![
            class!(NSImage),
            imageWithSystemSymbolName: &*name,
            accessibilityDescription: None::<&NSString>,
        ];
        let look: Retained<AnyObject> = msg_send![
            class!(NSImageSymbolConfiguration),
            configurationWithPointSize: f64::from(side),
            weight: weight,
        ];
        msg_send![&*image?, imageWithSymbolConfiguration: &*look]
    }
}

// AppKit draws with y up.
#[cfg(target_os = "macos")]
fn draw_image(image: &AnyObject, mut place: CGRect, context: &CGContext) {
    let rows = objc2_core_graphics::CGBitmapContextGetHeight(Some(context));
    place.origin.y = rows as f64 - place.origin.y - place.size.height;
    let class = class!(NSGraphicsContext);
    // SAFETY: the messages have the types that AppKit declares, and the context before is put back.
    unsafe {
        let own: Option<Retained<AnyObject>> =
            msg_send![class, graphicsContextWithCGContext: context, flipped: false];
        let _: () = msg_send![class, saveGraphicsState];
        let _: () = msg_send![class, setCurrentContext: own.as_deref()];
        let _: () = msg_send![image, drawInRect: place];
        let _: () = msg_send![class, restoreGraphicsState];
    }
}

#[cfg(not(target_os = "macos"))]
fn find_symbol(name: &str, weight: u16, side: f32) -> Option<Retained<AnyObject>> {
    let name = NSString::from_str(name);
    // SAFETY: the messages have the types that UIKit declares, and what may be nil is an option.
    unsafe {
        let look: Retained<AnyObject> = msg_send![
            class!(UIImageSymbolConfiguration),
            configurationWithPointSize: f64::from(side),
            weight: step_of(weight) as isize,
        ];
        msg_send![class!(UIImage), systemImageNamed: &*name, withConfiguration: &*look]
    }
}

#[cfg(not(target_os = "macos"))]
#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {
    fn UIGraphicsPushContext(context: &CGContext);
    fn UIGraphicsPopContext();
}

// UIKit draws with y down.
#[cfg(not(target_os = "macos"))]
fn draw_image(image: &AnyObject, place: CGRect, context: &CGContext) {
    let rows = objc2_core_graphics::CGBitmapContextGetHeight(Some(context));
    CGContext::translate_ctm(Some(context), 0.0, rows as f64);
    CGContext::scale_ctm(Some(context), 1.0, -1.0);
    // SAFETY: the context is alive while it is the current one, and `drawInRect:` takes a rectangle.
    unsafe {
        UIGraphicsPushContext(context);
        let _: () = msg_send![image, drawInRect: place];
        UIGraphicsPopContext();
    }
}
