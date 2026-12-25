//! Messages for a renderer that did not get those before: with a whole scene, or with what is other
//! since a copy that the renderer was given.

use std::sync::Arc;

use aratu_scene::{PictureRun, SlotRun, TexelRegion};
use bytemuck::Pod;

use super::{AtlasPart, LayerPart, RunPart, SceneChanges, StorePart};
use crate::mirror::{AtlasMirror, Columns, LayerMirror, SceneMirror};

impl SceneMirror {
    /// Returns a message with everything, for a renderer that has nothing. The messages after it go
    /// to both.
    pub fn whole(&self) -> SceneChanges {
        self.changes_since(&Self::default())
    }

    /// Returns a message for a renderer that has the scene as it was in `before`, an earlier copy.
    /// It takes long only for what changed since.
    pub fn changes_since(&self, before: &Self) -> SceneChanges {
        let views = self
            .order
            .iter()
            .map(|index| self.layer(*index).scroll_view);
        let mut message = SceneChanges {
            viewport: self.viewport,
            order: self.order.clone(),
            scroll_views: views.collect(),
            ramps: self.ramps,
            ..SceneChanges::default()
        };
        for index in self.order.iter().filter(|_| self.has_masks()) {
            let layer = self.layer(*index);
            let boxes = (layer.quads.rects(), layer.quads.styles());
            message.push_masking(*index, layer.masking, boxes);
        }
        let (mut runs, nothing) = (Vec::new(), LayerMirror::default());
        for (index, layer) in self.layers.iter().enumerate() {
            let old = before.layers.get(index).unwrap_or(&nothing);
            let first = message.shown.len();
            let has_other_pictures = !Arc::ptr_eq(&layer.pictures, &old.pictures);
            if has_other_pictures {
                PictureRun::collect(layer.pictures.rects(), layer.pictures.styles(), &mut runs);
                message.shown.extend_from_slice(&runs);
            }
            let stores = [
                message.push_columns(&layer.quads, &old.quads),
                message.push_columns(&layer.pictures, &old.pictures),
                message.push_columns(&layer.glyphs, &old.glyphs),
            ];
            message.layers.push(LayerPart {
                index,
                place: layer.place,
                track: layer.track.clone(),
                stores,
                native_view: layer.native_view,
                shown: has_other_pictures.then_some(first..message.shown.len()),
            });
        }
        for slot in 0..self.images.len().max(before.images.len()) {
            let image_in = |scene: &Self| scene.images.get(slot).cloned().flatten();
            match (image_in(before), image_in(self)) {
                (Some(then), Some(now)) if then.address() == now.address() => {}
                (_, Some(now)) => message.images.push((slot as u32, now)),
                (Some(_), None) => message.gone.push(slot as u32),
                (None, None) => {}
            }
        }
        message.atlas = self.atlas.part_since(&before.atlas);
        message
    }
}

impl AtlasMirror {
    fn part_since(&self, before: &Self) -> Option<AtlasPart> {
        let ((width, height), texels) = (self.size(), self.texels());
        let is_fresh = self.size() != before.size();
        let rows = if is_fresh {
            0..texels.height()
        } else {
            texels.rows_since(before.texels())
        };
        let rows = rows.start..rows.end.min(height);
        (!rows.is_empty()).then(|| AtlasPart {
            size: (width, height),
            fresh: is_fresh,
            region: TexelRegion {
                x: 0,
                y: rows.start,
                width,
                height: rows.end - rows.start,
            },
            texels: texels.clone(),
        })
    }
}

impl SceneChanges {
    fn push_columns<S: Pod + Default + PartialEq>(
        &mut self,
        columns: &Arc<Columns<S>>,
        before: &Arc<Columns<S>>,
    ) -> StorePart {
        let slots = columns.rects().len();
        let first = self.runs.len();
        let is_sent = slots > 0 && !Arc::ptr_eq(columns, before);
        if is_sent {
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
            room: is_sent.then(|| columns.room()),
            runs: first..self.runs.len(),
        }
    }
}
