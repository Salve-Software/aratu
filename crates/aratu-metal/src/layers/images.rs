//! The images of a scene, as what the compositor reads.

use aratu_scene::{Image, ImageStyle, Images};
use objc2::Message;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFType, CGPoint, CGRect, CGSize};
use objc2_quartz_core::CALayer;

#[derive(Default)]
pub(super) struct ImageSurfaces(Vec<Option<ImageSurface>>);

struct ImageSurface {
    generation: u32,
    contents: Retained<AnyObject>,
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

#[cfg(stills)]
fn contents_of(image: &Image) -> Option<Retained<AnyObject>> {
    use crate::stills::{Order, image_of};

    let size = [image.width(), image.height()].map(|side| side as usize);
    let still = image_of(image.pixels().to_vec(), size, Order::Rgba)?;
    let contents: &CFType = &still;
    let contents: &AnyObject = contents.as_ref();
    Some(contents.retain())
}

#[cfg(not(stills))]
fn contents_of(image: &Image) -> Option<Retained<AnyObject>> {
    let surface = crate::surface::surface_of(image)?;
    let contents: &CFType = &surface;
    let contents: &AnyObject = contents.as_ref();
    Some(contents.retain())
}

impl ImageSurface {
    fn new(generation: u32, image: &Image) -> Option<Self> {
        Some(Self {
            generation,
            contents: contents_of(image)?,
            size: (image.width(), image.height()),
        })
    }

    fn show(&self, node: &CALayer, style: &ImageStyle) {
        // SAFETY: the contents are a surface or an image, which a layer accepts.
        unsafe { node.setContents(Some(&self.contents)) };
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
