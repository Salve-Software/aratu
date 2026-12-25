//! Images in one color. How much of each pixel they cover goes to the atlas, as glyphs do, so that a
//! change of color sends no pixels and they are drawn along with the texts.

use std::cell::Cell;

use aratu_image::{Coverage, Frame, cover, is_quick_to_cover};
use aratu_scene::Scene;
use aratu_text::Weight;

use crate::element::media::ImageSource;
use crate::host::Host;

const QUICK_BYTES: usize = 256 * 256 * 4;
const LARGEST_SYMBOL: f32 = 1024.0;
// The text that the system has its icons beside, where nothing says another size.
const TEXT_BESIDE: f32 = 17.0;

pub(super) struct Shape {
    pub(super) coverage: Coverage,
    place: Cell<Option<Place>>,
}

#[derive(Clone, Copy)]
struct Place {
    region: [u16; 4],
    generation: u32,
}

impl Shape {
    pub(super) fn new(coverage: Coverage) -> Self {
        Self {
            coverage,
            place: Cell::new(None),
        }
    }
}

// Whether to make a shape in the frame that first shows it, and not a frame or two later.
pub(super) fn is_quick(source: &ImageSource) -> bool {
    match source {
        ImageSource::Pixels(image) => image.byte_len() <= QUICK_BYTES,
        ImageSource::Static(bytes) => is_quick_to_cover(bytes),
        ImageSource::Bytes(bytes) => is_quick_to_cover(bytes),
        ImageSource::System(..) => true,
        ImageSource::File(_) | ImageSource::Url(_) | ImageSource::Drawing(_) => false,
    }
}

pub(super) fn cover_now(source: &ImageSource, frame: &Frame) -> Option<Coverage> {
    match source {
        ImageSource::Pixels(image) => Some(Coverage::of_image(image, frame)),
        ImageSource::Static(bytes) => cover(bytes, frame, None).ok(),
        ImageSource::Bytes(bytes) => cover(bytes, frame, None).ok(),
        ImageSource::System(name, weight) => cover_symbol(name, *weight, frame),
        ImageSource::File(_) | ImageSource::Url(_) | ImageSource::Drawing(_) => None,
    }
}

fn cover_symbol(name: &str, weight: Weight, frame: &Frame) -> Option<Coverage> {
    let draw = aratu_shell::text_platform().draw_symbol?;
    let density = frame.density_at_own_size();
    let size = density.map_or(frame.longest_side() as f32, |by| TEXT_BESIDE * by);
    let mut symbol_size = [1.0; 2];
    let texels = draw(name, weight.0, size.min(LARGEST_SYMBOL), &mut |symbol| {
        symbol_size = symbol.map(|side| side / density.unwrap_or(1.0));
        let spot = frame.spot_of(symbol_size);
        (spot.size, spot.ends)
    });
    let texels = texels?;
    Some(frame.coverage(symbol_size, |_| texels))
}

impl Host {
    pub(super) fn region_of(&mut self, scene: &mut Scene, shape: &Shape) -> Option<[u16; 4]> {
        let generation = scene.atlas.generation();
        let known = shape.place.get();
        if let Some(place) = known.filter(|place| place.generation == generation) {
            return Some(place.region);
        }
        let Coverage { size, texels, .. } = &shape.coverage;
        let region = self.text().place_mask(*size, texels, scene)?;
        shape.place.set(Some(Place {
            region,
            generation: scene.atlas.generation(),
        }));
        Some(region)
    }
}
