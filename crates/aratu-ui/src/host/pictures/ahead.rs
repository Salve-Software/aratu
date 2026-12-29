//! Images that are loaded before anything shows them.

use aratu_scene::Scene;

use super::decoded::ImageKey;
use super::loading::ImageReader;
use crate::element::media::ImageSource;
use crate::host::{Host, with};

pub(super) struct Preload {
    source: ImageSource,
    size: [f32; 2],
}

/// Loads an image before anything shows it, such as that of the next page, for a box of `size`
/// points. An element that shows it then has it at once.
pub fn preload_image(source: impl Into<ImageSource>, size: [f32; 2]) {
    let source = source.into();
    with(|host| {
        host.pictures.decoded.reader = Some(ImageReader::NEW);
        host.pictures.preloads.push(Preload { source, size });
    });
}

impl Host {
    pub(crate) fn start_preloads(&mut self, scene: &Scene, scale: f32) {
        if self.pictures.preloads.is_empty() {
            return;
        }
        let waker = self.waker.clone();
        for Preload { source, size } in std::mem::take(&mut self.pictures.preloads) {
            let key = ImageKey::covering(&source, size, scale);
            let decoded = &mut self.pictures.decoded;
            decoded.load_ahead(scene, key, source, waker.as_ref());
        }
    }
}
