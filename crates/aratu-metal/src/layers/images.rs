//! The images of a scene as surfaces that the compositor reads.

use std::ptr::NonNull;

use aratu_scene::{Image, ImageStyle, Images};
use objc2_core_foundation::{CFRetained, CFType, CGPoint, CGRect, CGSize};
use objc2_io_surface::{IOSurfaceLockOptions, IOSurfaceRef};
use objc2_quartz_core::CALayer;

use crate::surface::bgra_surface;

#[derive(Default)]
pub(super) struct ImageSurfaces(Vec<Option<ImageSurface>>);

struct ImageSurface {
    generation: u32,
    surface: CFRetained<IOSurfaceRef>,
    size: (u32, u32),
}

impl ImageSurfaces {
    pub(super) fn show(&mut self, node: &CALayer, style: &ImageStyle, images: &Images) {
        match self.surface(style.image, images) {
            Some(surface) => surface.show(node, style),
            // SAFETY: clearing the contents is always allowed.
            None => unsafe { node.setContents(None) },
        }
    }

    fn surface(&mut self, image: u32, images: &Images) -> Option<&ImageSurface> {
        let slot = image as usize;
        let current = images.slot(image);
        let generation = current.map(|(generation, _)| generation);
        let known = self.0.get(slot).and_then(Option::as_ref);
        if known.map(|surface| surface.generation) != generation {
            if slot >= self.0.len() {
                self.0.resize_with(slot + 1, || None);
            }
            self.0[slot] =
                current.and_then(|(generation, image)| ImageSurface::new(generation, image));
        }
        self.0.get(slot)?.as_ref()
    }
}

impl ImageSurface {
    fn new(generation: u32, image: &Image) -> Option<Self> {
        let (width, height) = (image.width(), image.height());
        let surface = bgra_surface(width, height)?;
        let options = IOSurfaceLockOptions::empty();
        // SAFETY: a null seed is allowed.
        if unsafe { surface.lock(options, std::ptr::null_mut()) } != 0 {
            return None;
        }
        let stride = surface.bytes_per_row();
        let base: NonNull<u8> = surface.base_address().cast();
        for (row, texels) in image.pixels().chunks_exact(width as usize * 4).enumerate() {
            // SAFETY: the locked surface has `height` rows of `stride` bytes, `width` texels each.
            let line = unsafe {
                std::slice::from_raw_parts_mut(base.as_ptr().add(row * stride), texels.len())
            };
            for (to, from) in line.chunks_exact_mut(4).zip(texels.chunks_exact(4)) {
                to.copy_from_slice(&[from[2], from[1], from[0], from[3]]);
            }
        }
        // SAFETY: the surface was locked above with these same options.
        unsafe { surface.unlock(options, std::ptr::null_mut()) };
        Some(Self {
            generation,
            surface,
            size: (width, height),
        })
    }

    fn show(&self, node: &CALayer, style: &ImageStyle) {
        let contents: &CFType = &self.surface;
        // SAFETY: an `IOSurface` is one of the object types a layer accepts as its contents.
        unsafe { node.setContents(Some(contents.as_ref())) };
        let [x, y, width, height] = style.source.map(f64::from);
        let (x, width) = inset(x, width, f64::from(self.size.0));
        let (y, height) = inset(y, height, f64::from(self.size.1));
        node.setContentsRect(CGRect {
            origin: CGPoint { x, y },
            size: CGSize { width, height },
        });
    }
}

// Half a texel from the edges of a crop, so that filtering does not reach outside of it.
fn inset(start: f64, length: f64, total: f64) -> (f64, f64) {
    let before = if start > 0.0 { 0.5 } else { 0.0 };
    let after = if start + length < total { 0.5 } else { 0.0 };
    let length = (length - before - after).max(0.0);
    ((start + before) / total, length / total)
}
