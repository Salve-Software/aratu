//! A copy of a scene, for a thread that only gets its messages.

use aratu_scene::{
    AtlasTexels, GlyphStyle, Image, ImageStyle, NativeViewFrame, Placement, QuadStyle, Rect,
    ScrollView, Track,
};
use bytemuck::Pod;

use crate::Viewport;
use crate::changes::{SceneChanges, StoreChange};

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
    pub scroll_view: Option<ScrollView>,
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

/// The coverage of the letters, which it shares with the scene.
#[derive(Default)]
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
        &mut self,
        change: &StoreChange<'_, S>,
        mut changed: impl FnMut(Option<(Rect, S)>, Option<(Rect, S)>),
    ) {
        let slots = change.slots as usize;
        for (rect, style) in self.rects.iter().zip(&self.styles).skip(slots) {
            changed(Some((*rect, *style)), None);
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
                let (was, is) = ((*rect, *style), (new_rect, new_style));
                if was != is {
                    changed(Some(was), Some(is));
                    (*rect, *style) = is;
                }
            }
        }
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
            (layer.quads).apply(&change.quads, |was, is| {
                changed(index, SlotChange::new(was, is, SlotStyle::Quad));
            });
            (layer.pictures).apply(&change.pictures, |was, is| {
                changed(index, SlotChange::new(was, is, SlotStyle::Picture));
            });
            (layer.glyphs).apply(&change.glyphs, |was, is| {
                changed(index, SlotChange::new(was, is, SlotStyle::Glyph));
            });
        }
        for (index, view) in message.order().iter().zip(message.scroll_views()) {
            self.layers[*index as usize].scroll_view = *view;
        }
        self.apply_images(message, changed);
        if let Some(part) = message.atlas() {
            self.atlas = AtlasMirror {
                size: part.size,
                texels: part.texels.clone(),
            };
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
            let Columns { rects, styles, .. } = &layer.pictures;
            for (rect, style) in rects.iter().zip(styles) {
                if style.image == image {
                    visit(index, *rect, *style);
                }
            }
        }
    }
}
