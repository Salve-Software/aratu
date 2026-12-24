//! Images whose pixels are in a surface, which Core Animation and Metal read in place.

use std::ptr::NonNull;
use std::sync::Arc;

use aratu_scene::{Image, SharedPixels};
use objc2_core_foundation::CFRetained;
use objc2_io_surface::{IOSurfaceLockOptions, IOSurfaceRef};

use crate::surface::bgra_surface;

const READ: IOSurfaceLockOptions = IOSurfaceLockOptions::ReadOnly;
const WRITE: IOSurfaceLockOptions = IOSurfaceLockOptions::empty();

struct SurfacePixels(CFRetained<IOSurfaceRef>);

// SAFETY: a surface may be used from any thread, and this one is written before it is shared.
unsafe impl Send for SurfacePixels {}
// SAFETY: as above.
unsafe impl Sync for SurfacePixels {}

impl SharedPixels for SurfacePixels {
    fn copy(&self) -> Vec<u8> {
        let (width, height) = (self.0.width(), self.0.height());
        let mut rgba = Vec::with_capacity(width * height * 4);
        with_rows(&self.0, READ, |row| {
            let (texels, _) = row[..width * 4].as_chunks::<4>();
            rgba.extend(texels.iter().flat_map(|[b, g, r, a]| [*r, *g, *b, *a]));
        });
        rgba
    }
}

// Calls `visit` with each row of the locked surface; returns whether it could be locked.
fn with_rows(
    surface: &IOSurfaceRef,
    options: IOSurfaceLockOptions,
    mut visit: impl FnMut(&mut [u8]),
) -> bool {
    // SAFETY: a null seed is allowed.
    if unsafe { surface.lock(options, std::ptr::null_mut()) } != 0 {
        return false;
    }
    let stride = surface.bytes_per_row();
    let base: NonNull<u8> = surface.base_address().cast();
    for row in 0..surface.height() {
        // SAFETY: the locked surface has as many rows of `stride` bytes, and one is used at a time.
        visit(unsafe { std::slice::from_raw_parts_mut(base.as_ptr().add(row * stride), stride) });
    }
    // SAFETY: the surface was locked above with these same options.
    unsafe { surface.unlock(options, std::ptr::null_mut()) };
    true
}

pub(crate) fn surface_with(
    width: u32,
    height: u32,
    pixels: &[u8],
) -> Option<CFRetained<IOSurfaceRef>> {
    let surface = bgra_surface(width, height)?;
    let mut rows = pixels.chunks_exact(width as usize * 4);
    let is_written = with_rows(&surface, WRITE, |line| {
        let Some(row) = rows.next() else { return };
        let ((to, _), (from, _)) = (line.as_chunks_mut::<4>(), row.as_chunks::<4>());
        for (to, [r, g, b, a]) in to.iter_mut().zip(from) {
            *to = [*b, *g, *r, *a];
        }
    });
    is_written.then_some(surface)
}

pub(crate) fn surface_of(image: &Image) -> Option<&CFRetained<IOSurfaceRef>> {
    let pixels = image.shared_pixels()?.downcast_ref::<SurfacePixels>()?;
    Some(&pixels.0)
}

/// Moves the pixels of an image to a surface. It is the same image if there is no memory for one.
pub fn share_image(image: Image) -> Image {
    if image.shared_pixels().is_some() {
        return image;
    }
    share_pixels(image.width(), image.height(), &image.pixels()).unwrap_or(image)
}

/// Makes an image of premultiplied RGBA rows in a surface. `None` if there is no memory for one.
pub fn share_pixels(width: u32, height: u32, pixels: &[u8]) -> Option<Image> {
    if cfg!(stills) {
        return None;
    }
    let pixels = Arc::new(SurfacePixels(surface_with(width, height, pixels)?));
    Some(Image::shared(width, height, pixels))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_image_has_the_same_pixels() {
        let pixels: Vec<u8> = (0..7 * 5 * 4).map(|byte| byte as u8).collect();
        let own = Image::new(7, 5, pixels).expect("four bytes a texel");
        let shared = share_image(own.clone());
        assert_eq!(surface_of(&shared).is_some(), !cfg!(stills));
        assert_eq!(shared.pixels(), own.pixels());
        assert_eq!(share_image(shared.clone()), shared, "moved once");
    }
}
