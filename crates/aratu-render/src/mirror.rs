//! A copy of a scene, for a thread that only gets its messages.

use aratu_scene::{
    GlyphStyle, Image, ImageStyle, NativeViewFrame, Placement, QuadStyle, Rect, Track,
};
use bytemuck::Pod;

use crate::Viewport;
use crate::changes::{AtlasChange, SceneChanges, StoreChange};

/// A scene as its messages left it.
#[derive(Default)]
pub struct SceneMirror {
    pub(crate) viewport: Option<Viewport>,
    pub(crate) order: Vec<u32>,
    pub(crate) layers: Vec<LayerMirror>,
    pub(crate) images: Vec<Option<Image>>,
    pub(crate) atlas: AtlasMirror,
}

#[derive(Default)]
pub struct LayerMirror {
    pub place: Placement,
    pub track: Option<Track>,
    pub native_view: Option<NativeViewFrame>,
    pub quads: Columns<QuadStyle>,
    pub pictures: Columns<ImageStyle>,
    pub glyphs: Columns<GlyphStyle>,
}

/// The rectangles and the styles of the slots of a store.
pub struct Columns<S> {
    rects: Vec<Rect>,
    styles: Vec<S>,
    room: u32,
}

/// The coverage of the letters, in rows without padding.
#[derive(Default)]
pub struct AtlasMirror {
    size: (u32, u32),
    texels: Vec<u8>,
}

/// What a slot has, with its style.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SlotStyle {
    Quad(QuadStyle),
    Picture(ImageStyle),
    Glyph(GlyphStyle),
}

impl<S> Default for Columns<S> {
    fn default() -> Self {
        Self {
            rects: Vec::new(),
            styles: Vec::new(),
            room: 0,
        }
    }
}

impl<S: Pod + Default + PartialEq> Columns<S> {
    pub fn rects(&self) -> &[Rect] {
        &self.rects
    }

    pub fn styles(&self) -> &[S] {
        &self.styles
    }

    pub fn is_empty(&self) -> bool {
        self.rects.is_empty()
    }

    pub(crate) fn room(&self) -> u32 {
        self.room
    }

    fn apply(&mut self, change: &StoreChange<'_, S>, mut changed: impl FnMut(Rect, S)) {
        let slots = change.slots as usize;
        for (rect, style) in self.rects.iter().zip(&self.styles).skip(slots) {
            changed(*rect, *style);
        }
        self.room = change.room.unwrap_or(self.room);
        self.rects.resize(slots, Rect::default());
        self.styles.resize(slots, S::default());
        for update in change.runs() {
            let slots = update.run.slots.clone();
            let kept = (self.rects[slots.clone()].iter_mut()).zip(&mut self.styles[slots]);
            for (at, (rect, style)) in kept.enumerate() {
                let new_rect = update.rects.get(at).copied().unwrap_or(*rect);
                let new_style = update.styles.get(at).copied().unwrap_or(*style);
                if (new_rect, new_style) != (*rect, *style) {
                    changed(*rect, *style);
                    (*rect, *style) = (new_rect, new_style);
                    changed(*rect, *style);
                }
            }
        }
    }
}

impl AtlasMirror {
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn texels(&self) -> &[u8] {
        &self.texels
    }

    fn apply(&mut self, part: &AtlasChange<'_>) {
        let across = part.size.0 as usize;
        if part.fresh {
            self.size = part.size;
            self.texels.clear();
            self.texels.resize(across * part.size.1 as usize, 0);
        }
        let [x, y, width] =
            [part.region.x, part.region.y, part.region.width].map(|side| side as usize);
        for (y, row) in (y..).zip(part.texels.chunks_exact(width.max(1))) {
            self.texels[y * across + x..][..width].copy_from_slice(row);
        }
    }
}

impl SceneMirror {
    /// Returns the viewport of the last message.
    pub fn viewport(&self) -> Option<Viewport> {
        self.viewport
    }

    /// Returns the layer indices in paint order, back to front.
    pub fn order(&self) -> &[u32] {
        &self.order
    }

    pub fn layer(&self, index: u32) -> &LayerMirror {
        &self.layers[index as usize]
    }

    /// Returns whether a layer still moves along a track.
    pub fn is_playing(&self) -> bool {
        self.layers.iter().any(|layer| layer.track.is_some())
    }

    pub fn layers_mut(&mut self) -> &mut [LayerMirror] {
        &mut self.layers
    }

    pub fn image(&self, slot: u32) -> Option<&Image> {
        self.images.get(slot as usize)?.as_ref()
    }

    pub fn atlas(&self) -> &AtlasMirror {
        &self.atlas
    }

    /// Takes a message, and tells `changed` what each slot that is other had and what it has now,
    /// with the index of its layer. A picture is other also when its image is.
    pub fn apply(
        &mut self,
        message: &SceneChanges,
        mut changed: impl FnMut(usize, Rect, SlotStyle),
    ) {
        let Some(viewport) = message.viewport() else {
            return;
        };
        self.viewport = Some(viewport);
        self.order.clear();
        self.order.extend_from_slice(message.order());
        for change in message.layers() {
            let index = change.index;
            if index >= self.layers.len() {
                self.layers.resize_with(index + 1, LayerMirror::default);
            }
            let layer = &mut self.layers[index];
            layer.place = change.place;
            layer.track = change.track.cloned();
            layer.native_view = change.native_view;
            (layer.quads).apply(&change.quads, |rect, style| {
                changed(index, rect, SlotStyle::Quad(style));
            });
            (layer.pictures).apply(&change.pictures, |rect, style| {
                changed(index, rect, SlotStyle::Picture(style));
            });
            (layer.glyphs).apply(&change.glyphs, |rect, style| {
                changed(index, rect, SlotStyle::Glyph(style));
            });
        }
        self.apply_images(message, changed);
        if let Some(part) = message.atlas() {
            self.atlas.apply(&part);
        }
    }

    fn apply_images(
        &mut self,
        message: &SceneChanges,
        mut changed: impl FnMut(usize, Rect, SlotStyle),
    ) {
        for slot in message.removed_images() {
            if let Some(image) = self.images.get_mut(*slot as usize) {
                *image = None;
            }
        }
        for (slot, image) in message.images() {
            let at = *slot as usize;
            if at >= self.images.len() {
                self.images.resize(at + 1, None);
            }
            self.images[at] = Some(image.clone());
            for (index, layer) in self.layers.iter().enumerate() {
                let Columns { rects, styles, .. } = &layer.pictures;
                let of_image = rects
                    .iter()
                    .zip(styles)
                    .filter(|(_, style)| style.image == *slot);
                for (rect, style) in of_image {
                    changed(index, *rect, SlotStyle::Picture(*style));
                }
            }
        }
    }
}
