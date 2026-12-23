//! The message that gives a renderer a whole scene.

use aratu_scene::{AtlasRegion, PictureRun, SlotRun};
use bytemuck::Pod;

use super::{AtlasPart, LayerPart, RunPart, SceneChanges, StorePart};
use crate::mirror::{Columns, SceneMirror};

impl SceneMirror {
    /// Returns a message with everything, for a renderer that has nothing. The messages after it go
    /// to both.
    pub fn whole(&self) -> SceneChanges {
        let mut message = SceneChanges {
            viewport: self.viewport,
            order: self.order.clone(),
            ..SceneChanges::default()
        };
        let mut runs = Vec::new();
        for (index, layer) in self.layers.iter().enumerate() {
            let first = message.shown.len();
            PictureRun::collect(layer.pictures.rects(), layer.pictures.styles(), &mut runs);
            message.shown.extend_from_slice(&runs);
            let stores = [
                message.push_columns(&layer.quads),
                message.push_columns(&layer.pictures),
                message.push_columns(&layer.glyphs),
            ];
            message.layers.push(LayerPart {
                index,
                place: layer.place,
                track: layer.track.clone(),
                stores,
                native_view: layer.native_view,
                shown: Some(first..message.shown.len()),
            });
        }
        let images = (0..).zip(&self.images);
        (message.images).extend(images.filter_map(|(slot, image)| Some((slot, image.clone()?))));
        let size = self.atlas.size();
        if size != (0, 0) {
            let region = AtlasRegion {
                x: 0,
                y: 0,
                width: size.0,
                height: size.1,
            };
            message.texels.extend_from_slice(self.atlas.texels());
            message.atlas = Some(AtlasPart {
                size,
                fresh: true,
                region,
            });
        }
        message
    }
}

impl SceneChanges {
    fn push_columns<S: Pod + Default + PartialEq>(&mut self, columns: &Columns<S>) -> StorePart {
        let slots = columns.rects().len();
        let first = self.runs.len();
        if slots > 0 {
            let rects = self.cells.len();
            self.cells
                .extend_from_slice(bytemuck::cast_slice(columns.rects()));
            self.cells
                .extend_from_slice(bytemuck::cast_slice(columns.styles()));
            self.runs.push(RunPart {
                run: SlotRun {
                    slots: 0..slots,
                    rects: true,
                    styles: true,
                },
                rects: Some(rects),
                styles: Some(rects + slots),
            });
        }
        StorePart {
            slots: slots as u32,
            room: (slots > 0).then(|| columns.room()),
            runs: first..self.runs.len(),
        }
    }
}
