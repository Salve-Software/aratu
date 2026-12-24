//! Images whose pixels are in a surface, which Core Animation and Metal read in place.

use std::sync::Arc;

use aratu_scene::{Image, SharedPixels};
use objc2_core_foundation::CFRetained;
use objc2_io_surface::IOSurfaceRef;

use crate::locked::Locked;
use crate::surface::bgra_surface;

struct SurfacePixels(CFRetained<IOSurfaceRef>);

// SAFETY: a surface may be used from any thread, and this one is written before it is shared.
unsafe impl Send for SurfacePixels {}
// SAFETY: as above.
unsafe impl Sync for SurfacePixels {}

impl SharedPixels for SurfacePixels {
    fn copy(&self) -> Vec<u8> {
        read_rgba(&self.0)
    }
}

fn write_bgra(to: &mut [u8], rgba: &[u8]) {
    let ((to, _), (from, _)) = (to.as_chunks_mut::<4>(), rgba.as_chunks::<4>());
    for (to, [r, g, b, a]) in to.iter_mut().zip(from) {
        *to = [*b, *g, *r, *a];
    }
}

pub(crate) fn read_rgba(surface: &IOSurfaceRef) -> Vec<u8> {
    let Some(texels) = Locked::to_read(surface) else {
        return Vec::new();
    };
    let whole = texels.whole();
    let mut rgba = Vec::with_capacity(whole.width as usize * whole.height as usize * 4);
    for row in texels.rows(whole) {
        let (row, _) = row.as_chunks::<4>();
        rgba.extend(row.iter().flat_map(|[b, g, r, a]| [*r, *g, *b, *a]));
    }
    rgba
}

pub(crate) fn surface_with(
    width: u32,
    height: u32,
    pixels: &[u8],
) -> Option<CFRetained<IOSurfaceRef>> {
    let surface = bgra_surface(width, height)?;
    let mut texels = Locked::to_write(&surface)?;
    let rows = pixels.chunks_exact(width as usize * 4);
    for (to, from) in texels.rows_mut(texels.whole()).zip(rows) {
        write_bgra(to, from);
    }
    drop(texels);
    Some(surface)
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
