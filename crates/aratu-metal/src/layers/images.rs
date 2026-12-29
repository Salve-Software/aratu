//! The images of a scene, as what the compositor reads.

use aratu_scene::{Image, ImageStyle, Images, Rect};
use objc2::Message;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFType, CGPoint, CGRect, CGSize};
use objc2_quartz_core::CALayer;

use crate::shared_image::{surface_of, surface_with};
use crate::tracks::{self, Timing};

#[derive(Default)]
pub(crate) struct ImageSurfaces(Vec<Option<ImageSurface>>);

struct ImageSurface {
    generation: u32,
    contents: Retained<AnyObject>,
    size: [u32; 2],
}

impl ImageSurfaces {
    pub(crate) fn show(&mut self, node: &CALayer, image: u32, images: &Images) {
        let surface = self.surface(image, images);
        let contents = surface.map(|surface| &*surface.contents);
        // SAFETY: the contents are a surface or an image, which a layer accepts, or nothing.
        unsafe { node.setContents(contents) };
    }

    // A node whose image was removed shows none.
    pub(super) fn is_any_on(node: &CALayer) -> bool {
        // SAFETY: the contents are not used.
        unsafe { node.contents() }.is_some()
    }

    pub(super) fn cut(&self, node: &CALayer, style: &ImageStyle, drawn: Rect, stretch: [f32; 2]) {
        if let Some(part) = self.part_in(style, drawn, stretch) {
            node.setContentsRect(part);
        }
    }

    pub(super) fn animate_cut(
        &self,
        node: &CALayer,
        style: &ImageStyle,
        laid_out: Rect,
        sizes: &[Rect],
        timing: Timing,
    ) {
        let stretch = |size: &Rect| [size.w - laid_out.w, size.h - laid_out.h];
        let part = |size: &Rect| self.part_in(style, *size, stretch(size));
        if let Some(parts) = sizes.iter().map(part).collect::<Option<Vec<_>>>() {
            tracks::play_contents_rects(node, &parts, timing);
        }
    }

    fn part_in(&self, style: &ImageStyle, drawn: Rect, stretch: [f32; 2]) -> Option<CGRect> {
        let size = self.0.get(style.image() as usize)?.as_ref()?.size;
        let source = style.source_in([drawn.w, drawn.h], stretch, size);
        let [x, y, width, height] = source.map(f64::from);
        let [across, down] = size.map(f64::from);
        let (x, width) = inset(x, width, across);
        let (y, height) = inset(y, height, down);
        Some(CGRect {
            origin: CGPoint { x, y },
            size: CGSize { width, height },
        })
    }

    pub(super) fn forget(&mut self, image: u32) {
        if let Some(surface) = self.0.get_mut(image as usize) {
            *surface = None;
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
fn still_of(image: &Image) -> Option<Retained<AnyObject>> {
    use crate::stills::{Order, image_of};

    let size = [image.width(), image.height()].map(|side| side as usize);
    let still = image_of(image.pixels().into_owned(), size, Order::Rgba)?;
    let contents: &CFType = &still;
    let contents: &AnyObject = contents.as_ref();
    Some(contents.retain())
}

fn contents_of(image: &Image) -> Option<Retained<AnyObject>> {
    let shared = surface_of(image).cloned();
    #[cfg(stills)]
    if shared.is_none() && !crate::shared_image::is_worth_a_surface(image.byte_len()) {
        return still_of(image);
    }
    let (width, height) = (image.width(), image.height());
    let surface = shared.or_else(|| surface_with(width, height, &image.pixels()))?;
    let contents: &CFType = &surface;
    let contents: &AnyObject = contents.as_ref();
    Some(contents.retain())
}

impl ImageSurface {
    fn new(generation: u32, image: &Image) -> Option<Self> {
        Some(Self {
            generation,
            contents: contents_of(image)?,
            size: [image.width(), image.height()],
        })
    }
}

// Half a texel from the edges of a crop, so that filtering does not reach outside of it.
fn inset(start: f64, length: f64, total: f64) -> (f64, f64) {
    let before = if start > 0.0 { 0.5 } else { 0.0 };
    let after = if start + length < total { 0.5 } else { 0.0 };
    let length = (length - before - after).max(0.0);
    ((start + before) / total, length / total)
}
