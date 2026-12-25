//! A copy of a scene, for a thread that only gets its messages.

use std::sync::Arc;

use aratu_scene::{
    AtlasTexels, GlyphStyle, Image, ImageStyle, MaskPart, Masking, NativeViewFrame, Placement,
    QuadStyle, Rect, ScrollView, Track,
};
use bytemuck::Pod;

use crate::Viewport;
use crate::changes::{SceneChanges, StoreChange};

/// A scene as its messages left it. A copy shares what is in the layers until one of both changes.
#[derive(Clone, Default)]
pub struct SceneMirror {
    pub(crate) viewport: Option<Viewport>,
    pub(crate) order: Vec<u32>,
    pub(crate) layers: Vec<LayerMirror>,
    pub(crate) images: Vec<Option<Image>>,
    pub(crate) ramps: Option<u32>,
    pub(crate) atlas: AtlasMirror,
    has_masks: bool,
}

#[derive(Clone, Default)]
pub struct LayerMirror {
    pub place: Placement,
    pub track: Option<Track>,
    pub scroll_view: Option<ScrollView>,
    pub masking: Masking,
    pub native_view: Option<NativeViewFrame>,
    pub quads: Arc<Columns<QuadStyle>>,
    pub pictures: Arc<Columns<ImageStyle>>,
    pub glyphs: Arc<Columns<GlyphStyle>>,
}

/// The rectangles and the styles of the slots of a store.
#[derive(Clone)]
pub struct Columns<S> {
    rects: Vec<Rect>,
    styles: Vec<S>,
    room: u32,
}

/// The coverage of the letters, which it shares with the scene.
#[derive(Clone, Default)]
pub struct AtlasMirror {
    size: (u32, u32),
    texels: AtlasTexels,
}

/// What a slot has, with its style.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SlotStyle {
    Quad(QuadStyle),
    Picture(ImageStyle),
    Glyph(GlyphStyle),
}

/// What a slot had before a message and what it has now, or nothing where it was not there.
#[derive(Clone, Copy, Debug)]
pub struct SlotChange {
    pub was: Option<(Rect, SlotStyle)>,
    pub is: Option<(Rect, SlotStyle)>,
}

impl SlotChange {
    fn new<S>(was: Option<(Rect, S)>, is: Option<(Rect, S)>, style: fn(S) -> SlotStyle) -> Self {
        let slot = |slot: Option<(Rect, S)>| slot.map(|(rect, own)| (rect, style(own)));
        Self {
            was: slot(was),
            is: slot(is),
        }
    }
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

    fn apply(
        shared: &mut Arc<Self>,
        change: &StoreChange<'_, S>,
        mut changed: impl FnMut(Option<(Rect, S)>, Option<(Rect, S)>),
    ) {
        if change.is_nothing(shared.rects.len()) {
            return;
        }
        let (slots, own) = (change.slots as usize, Arc::make_mut(shared));
        for (rect, style) in own.rects.iter().zip(&own.styles).skip(slots) {
            changed(Some((*rect, *style)), None);
        }
        own.room = change.room.unwrap_or(own.room);
        own.rects.resize(slots, Rect::default());
        own.styles.resize(slots, S::default());
        for update in change.runs() {
            let slots = update.run.slots.clone();
            let kept = (own.rects[slots.clone()].iter_mut()).zip(&mut own.styles[slots]);
            for (at, (rect, style)) in kept.enumerate() {
                let new_rect = update.rects.get(at).copied().unwrap_or(*rect);
                let new_style = update.styles.get(at).copied().unwrap_or(*style);
                let (was, is) = ((*rect, *style), (new_rect, new_style));
                if was != is {
                    changed(Some(was), Some(is));
                    (*rect, *style) = is;
                }
            }
        }
    }
}

impl LayerMirror {
    fn each_slot(&self, mut visit: impl FnMut((Rect, SlotStyle))) {
        let quads = self.quads.rects.iter().zip(&self.quads.styles);
        quads.for_each(|(rect, style)| visit((*rect, SlotStyle::Quad(*style))));
        let pictures = self.pictures.rects.iter().zip(&self.pictures.styles);
        pictures.for_each(|(rect, style)| visit((*rect, SlotStyle::Picture(*style))));
        let glyphs = self.glyphs.rects.iter().zip(&self.glyphs.styles);
        glyphs.for_each(|(rect, style)| visit((*rect, SlotStyle::Glyph(*style))));
    }
}

impl AtlasMirror {
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn texels(&self) -> &AtlasTexels {
        &self.texels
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

    pub fn has_masks(&self) -> bool {
        self.has_masks
    }

    /// Returns the part that a layer has in the outermost mask inside of `outer`.
    pub fn mask_inside(&self, index: u32, outer: Option<MaskPart>) -> Option<MaskPart> {
        let masking = |base: aratu_scene::LayerId| self.layers[base.index()].masking;
        self.layer(index).masking.next_inside(outer, masking)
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

    /// Returns the image that has the gradients of the scene, each in the row of its number.
    pub fn ramps(&self) -> Option<&Image> {
        self.image(self.ramps?)
    }

    pub fn atlas(&self) -> &AtlasMirror {
        &self.atlas
    }

    /// Takes a message, and tells `changed` of each slot that is other now, with the index of its
    /// layer. A picture is other where its image is.
    pub fn apply(&mut self, message: &SceneChanges, mut changed: impl FnMut(usize, SlotChange)) {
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
            Columns::apply(&mut layer.quads, &change.quads, |was, is| {
                changed(index, SlotChange::new(was, is, SlotStyle::Quad));
            });
            Columns::apply(&mut layer.pictures, &change.pictures, |was, is| {
                changed(index, SlotChange::new(was, is, SlotStyle::Picture));
            });
            Columns::apply(&mut layer.glyphs, &change.glyphs, |was, is| {
                changed(index, SlotChange::new(was, is, SlotStyle::Glyph));
            });
        }
        for (index, view) in message.order().iter().zip(message.scroll_views()) {
            self.layers[*index as usize].scroll_view = *view;
        }
        self.apply_masks(message, &mut changed);
        self.apply_images(message, changed);
        self.ramps = message.ramps();
        if let Some(part) = message.atlas() {
            self.atlas = AtlasMirror {
                size: part.size,
                texels: part.texels.clone(),
            };
        }
    }

    // A layer that goes in or out of a mask looks different all over.
    fn apply_masks(&mut self, message: &SceneChanges, mut changed: impl FnMut(usize, SlotChange)) {
        let had_masks = std::mem::replace(&mut self.has_masks, !message.masks().is_empty());
        if !had_masks && !self.has_masks {
            return;
        }
        let mut maskings = vec![Masking::default(); self.layers.len()];
        for (index, masking) in message.order().iter().zip(message.masks()) {
            maskings[*index as usize] = *masking;
        }
        for (index, masking) in maskings.into_iter().enumerate() {
            let layer = &mut self.layers[index];
            if std::mem::replace(&mut layer.masking, masking) != masking {
                layer.each_slot(|slot| {
                    let (was, is) = (None, Some(slot));
                    changed(index, SlotChange { was, is });
                });
            }
        }
    }

    fn apply_images(&mut self, message: &SceneChanges, mut changed: impl FnMut(usize, SlotChange)) {
        let mut changed = |index: usize, rect: Rect, style: ImageStyle| {
            let picture = Some((rect, style));
            changed(index, SlotChange::new(None, picture, SlotStyle::Picture));
        };
        for slot in message.removed_images() {
            if let Some(image) = self.images.get_mut(*slot as usize) {
                *image = None;
                self.each_picture_of(*slot, &mut changed);
            }
        }
        for (slot, image) in message.images() {
            let at = *slot as usize;
            if at >= self.images.len() {
                self.images.resize(at + 1, None);
            }
            self.images[at] = Some(image.clone());
            self.each_picture_of(*slot, &mut changed);
        }
        for change in message.image_changes() {
            let image = self.images.get_mut(change.slot as usize);
            let Some(image) = image.and_then(Option::as_mut) else {
                continue;
            };
            let rows = change.rows.chunks_exact(change.region.width as usize * 4);
            image.write(change.region, rows);
            self.each_picture_of(change.slot, |index, rect, style| {
                changed(index, style.place_of(change.region, rect), style);
            });
        }
    }

    fn each_picture_of(&self, image: u32, mut visit: impl FnMut(usize, Rect, ImageStyle)) {
        for (index, layer) in self.layers.iter().enumerate() {
            let Columns { rects, styles, .. } = &*layer.pictures;
            for (rect, style) in rects.iter().zip(styles) {
                if style.image() == image {
                    visit(index, *rect, *style);
                }
            }
        }
    }
}
