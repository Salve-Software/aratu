//! The elements that show an image, and where each of them does.

pub(crate) mod decoded;
mod shapes;

use std::rc::Rc;

use aratu_image::Fit;
use aratu_reactive::untrack;
use aratu_scene::{
    Corners, GlyphId, GlyphStyle, ImageId, ImageStyle, Layer, LayerId, PictureId, Rect, Rgba, Scene,
};
use aratu_shell::Waker;
use aratu_vector::Rasterizer;

use super::bindings::{Binding, first_tint};
use super::culling::CulledItem;
use super::flush::snap_from;
use super::sketches::{LastSketch, corners_in, part_of};
use super::{Host, with};
use crate::element::media::{ImageSource, ImageSpec};
use crate::element::props::Prop;
use decoded::{DecodedImages, ImageKey, Texels};
use shapes::Shape;

const LONGEST_SHAPE: f32 = 2_048.0;

pub(super) struct ShownImage {
    source: ImageSource,
    fit: Fit,
    tint: Option<Rgba>,
    layer: LayerId,
    pane: usize,
    key: Option<ImageKey>,
    last: Option<ImageKey>,
    pixels_per_point: f32,
    mark: Option<Mark>,
    image: Option<ImageId>,
    image_size: Option<[f32; 2]>,
}

// What stands for an image in its layer.
#[derive(Clone, Copy)]
enum Mark {
    Picture(PictureId),
    Glyph(GlyphId),
}

enum Look {
    Picture(ImageStyle),
    Glyph(GlyphStyle),
}

impl Mark {
    fn remove_from(self, layer: &mut Layer) {
        match self {
            Self::Picture(id) => {
                layer.pictures.remove(id);
            }
            Self::Glyph(id) => {
                layer.glyphs.remove(id);
            }
        }
    }
}

impl ShownImage {
    fn is_shape(&self) -> bool {
        match self.source {
            ImageSource::System(..) => true,
            ImageSource::Drawing(_) => false,
            _ => self.tint.is_some(),
        }
    }

    fn put(&mut self, layer: &mut Layer, placed: Option<(Rect, Look)>, is_other: bool) {
        match (placed, self.mark) {
            (Some((rect, Look::Picture(style))), Some(Mark::Picture(id)))
                if layer.pictures.contains(id) =>
            {
                layer.pictures.set_rect(id, rect);
                layer.pictures.set_style(id, style);
                if is_other {
                    layer.pictures.touch(id);
                }
            }
            (Some((rect, Look::Glyph(style))), Some(Mark::Glyph(id)))
                if layer.glyphs.contains(id) =>
            {
                layer.glyphs.set_rect(id, rect);
                layer.glyphs.set_style(id, style);
            }
            (placed, before) => {
                if let Some(before) = before {
                    before.remove_from(layer);
                }
                self.mark = placed.map(|(rect, look)| match look {
                    Look::Picture(style) => Mark::Picture(layer.pictures.insert(rect, style)),
                    Look::Glyph(style) => Mark::Glyph(layer.glyphs.insert(rect, style)),
                });
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Pictures {
    pub(super) of_node: Vec<Option<usize>>,
    pub(super) changed: Vec<usize>,
    pub(super) reframed: bool,
    pub(super) shown: Vec<Option<ShownImage>>,
    pub(super) free: Vec<usize>,
    decoded: DecodedImages,
    pub(super) rasterizer: Rasterizer,
    pub(super) last_sketch: Option<LastSketch>,
    pub(super) waker: Option<Waker>,
}

impl Pictures {
    pub(super) fn was_shown(&self, node: usize) -> bool {
        let shown = self.of_node[node].and_then(|index| self.shown[index].as_ref());
        shown.is_some_and(|shown| shown.image_size.is_some())
    }
}

impl Host {
    pub(super) fn add_picture(
        &mut self,
        (layer, pane, node): (LayerId, usize, usize),
        spec: ImageSpec,
        bindings: &mut Vec<Binding>,
    ) {
        let source = match spec.source {
            Prop::Fixed(source) => source,
            Prop::Reactive(read) => {
                let first = untrack(&read);
                bindings.push(Binding::Image(node, read));
                first
            }
        };
        let shown = ShownImage {
            source,
            fit: spec.fit,
            tint: first_tint(node, spec.tint, bindings),
            layer,
            pane,
            key: None,
            last: None,
            pixels_per_point: 1.0,
            mark: None,
            image: None,
            image_size: None,
        };
        let pictures = &mut self.pictures;
        let index = if let Some(index) = pictures.free.pop() {
            pictures.shown[index] = Some(shown);
            index
        } else {
            pictures.shown.push(Some(shown));
            pictures.shown.len() - 1
        };
        self.pictures.of_node[node] = Some(index);
        self.track_item(pane, CulledItem::Image(node));
    }

    pub(super) fn change_picture(
        &mut self,
        node: usize,
        spec: ImageSpec,
        bindings: &mut Vec<Binding>,
    ) {
        match spec.source {
            Prop::Fixed(source) => self.set_image(node, source),
            Prop::Reactive(read) => bindings.push(Binding::Image(node, read)),
        }
        let tint = first_tint(node, spec.tint, bindings);
        let shown = self.pictures.of_node[node].and_then(|at| self.pictures.shown[at].as_mut());
        if let Some(shown) = shown {
            (shown.fit, shown.tint) = (spec.fit, tint);
            self.pictures.changed.push(node);
        }
    }

    pub(super) fn move_picture(
        &mut self,
        scene: &mut Scene,
        node: usize,
        layer: LayerId,
    ) -> Option<LayerId> {
        let shown = self.pictures.shown[self.pictures.of_node[node]?].as_mut()?;
        let from = std::mem::replace(&mut shown.layer, layer);
        if let Some(mark) = shown.mark.take() {
            mark.remove_from(&mut scene[from]);
        }
        self.pending.unculled.push(CulledItem::Image(node));
        Some(from)
    }

    pub(super) fn set_pane_of_picture(&mut self, node: usize, pane: usize) {
        let shown = self.pictures.of_node[node].map(|index| &mut self.pictures.shown[index]);
        if let Some(shown) = shown.and_then(Option::as_mut) {
            shown.pane = pane;
        }
    }

    pub(super) fn pane_of_image(&self, node: usize) -> Option<usize> {
        let shown = self.pictures.shown[self.pictures.of_node[node]?].as_ref()?;
        Some(shown.pane)
    }

    pub(super) fn set_image(&mut self, node: usize, source: ImageSource) {
        let Some(index) = self.pictures.of_node[node] else {
            return;
        };
        let shown = self.pictures.shown[index].as_mut().expect("a shown image");
        if shown.source != source {
            shown.source = source;
            self.pictures.changed.push(node);
        }
    }

    pub(super) fn set_tint(&mut self, node: usize, tint: Option<Rgba>) {
        if let Some(field) = self.fields.by_node.get_mut(&node) {
            field.set_tint(tint);
            return self.fields_changed();
        }
        let shown = self.pictures.of_node[node].and_then(|at| self.pictures.shown[at].as_mut());
        let before = shown.map(|shown| std::mem::replace(&mut shown.tint, tint));
        if before.is_some_and(|before| before != tint) {
            self.pictures.changed.push(node);
        }
    }

    pub(super) fn place_picture(
        &mut self,
        scene: &mut Scene,
        node: usize,
        near: bool,
        scale: f32,
        detail: f32,
    ) {
        let Some(index) = self.pictures.of_node[node] else {
            return;
        };
        let frame = self.nodes.frames[node];
        let look = &self.boxes.styles[node];
        let rounding = (look.corner_radius(), look.rounded());
        let shown = self.pictures.shown[index].as_mut().expect("a shown image");
        let mut density = scale * detail;
        if shown.is_shape() {
            density = density.min(LONGEST_SHAPE / frame.w.max(frame.h).max(1.0));
        }
        shown.pixels_per_point = density;
        let is_wanted = near && frame.w > 0.0 && frame.h > 0.0;
        let wanted = is_wanted.then(|| ImageKey::new(shown, frame, rounding, density));
        if shown.key != wanted && !self.repaint(scene, node, wanted.as_ref()) {
            let shown = self.pictures.shown[index].as_mut().expect("a shown image");
            let (now, last) = (shown.key.take(), shown.last.take());
            let mut stays = None;
            for key in [now, last].into_iter().flatten() {
                let is_same = wanted
                    .as_ref()
                    .is_some_and(|wanted| wanted.has_origin_of(&key));
                let decoded = &mut self.pictures.decoded;
                if stays.is_none() && is_same && decoded.is_ready(&key) {
                    stays = Some(key);
                } else {
                    decoded.release(scene, &key, node);
                }
            }
            if let Some(key) = &wanted {
                self.acquire(scene, key, node);
                let decoded = &self.pictures.decoded;
                if stays.is_none() && !decoded.is_ready(key) {
                    stays = decoded.other_size_of(key, scene);
                    if let Some(other) = &stays {
                        self.acquire(scene, other, node);
                    }
                }
            }
            if let Some(shown) = self.pictures.shown[index].as_mut() {
                (shown.key, shown.last) = (wanted, stays);
            }
        }
        self.show_picture(scene, node, scale);
    }

    fn show_picture(&mut self, scene: &mut Scene, node: usize, scale: f32) {
        let Some(index) = self.pictures.of_node[node] else {
            return;
        };
        let pictures = &mut self.pictures;
        let shown = pictures.shown[index].as_mut().expect("a shown image");
        let is_made = |key: &ImageKey| pictures.decoded.is_ready(key);
        let is_exact = shown.key.as_ref().is_some_and(is_made);
        if let Some(last) = shown.last.take_if(|_| is_exact) {
            pictures.decoded.release(scene, &last, node);
        }
        let key = if is_exact { &shown.key } else { &shown.last };
        let ready = key.as_ref().and_then(|key| pictures.decoded.ready(key));
        let (image, placed) = match ready.cloned() {
            None => (None, None),
            Some(Texels::Image(image)) => {
                let placed = self.picture_of(scene, (node, index), image, scale);
                (Some(image), placed)
            }
            Some(Texels::Shape(shape)) => {
                let how = (scale, is_exact);
                (None, self.glyph_of(scene, (node, index), &shape, how))
            }
        };
        if let Some((size, ..)) = &placed {
            self.note_size_of_image(node, *size);
        }
        let frame = self.nodes.frames[node];
        let placed = placed.filter(|_| frame.w > 0.0 && frame.h > 0.0);
        let shown = self.pictures.shown[index].as_mut().expect("a shown image");
        let is_other = std::mem::replace(&mut shown.image, image) != image;
        let layer = &mut scene[shown.layer];
        shown.put(layer, placed.map(|(_, rect, look)| (rect, look)), is_other);
    }

    fn picture_of(
        &self,
        scene: &Scene,
        (node, index): (usize, usize),
        id: ImageId,
        scale: f32,
    ) -> Option<([f32; 2], Rect, Look)> {
        let image = scene.images.get(id)?;
        let size = [image.width(), image.height()];
        let shown = self.pictures.shown[index].as_ref()?;
        let part = shown.key.as_ref();
        let part = part.and_then(|key| self.pictures.decoded.part(key));
        let (frame, look) = (self.nodes.frames[node], &self.boxes.styles[node]);
        let (radius, corners) = (look.corner_radius(), look.rounded());
        let corners = part.map_or(corners, |part| corners_in(frame, part, corners));
        let frame = part.map_or(frame, |part| part_of(frame, part));
        let (rect, style) = fitted(frame, size, shown.fit, (radius, corners), id);
        let rect = snap_from(self.panes.corner_of(shown.layer), rect, scale);
        Some((size.map(|side| side as f32), rect, Look::Picture(style)))
    }

    // Texels go to pixels one by one, which a side rounded apart from the other could spoil.
    fn glyph_of(
        &mut self,
        scene: &mut Scene,
        (node, index): (usize, usize),
        shape: &Rc<Shape>,
        (scale, is_exact): (f32, bool),
    ) -> Option<([f32; 2], Rect, Look)> {
        let [x, y, width, height] = self.region_of(scene, shape)?;
        let shown = self.pictures.shown[index].as_ref()?;
        let (frame, size) = (self.nodes.frames[node], shape.coverage.image_size);
        let whole = match shown.fit {
            Fit::Contain => contained(frame, size),
            Fit::Cover | Fit::Fill => frame,
        };
        let mut rect = snap_from(self.panes.corner_of(shown.layer), whole, scale);
        if is_exact {
            [rect.w, rect.h] = [width, height].map(|side| f32::from(side) / shown.pixels_per_point);
        }
        let color = shown.tint.unwrap_or(Rgba::BLACK);
        let style = GlyphStyle::new(x, y, width, height, color);
        Some((size, rect, Look::Glyph(style)))
    }

    fn note_size_of_image(&mut self, node: usize, size: [f32; 2]) {
        let clips = self.clips(node);
        let index = self.pictures.of_node[node];
        let Some(shown) = index.and_then(|at| self.pictures.shown[at].as_mut()) else {
            return;
        };
        let is_other = shown.image_size.replace(size) != Some(size);
        self.pictures.reframed |= is_other && clips && shown.fit == Fit::Contain;
    }

    pub(super) fn painted_frame(&self, node: usize) -> Rect {
        let frame = self.nodes.frames[node];
        let shown = self.pictures.of_node[node];
        let shown = shown.and_then(|index| self.pictures.shown[index].as_ref());
        let is_bare = |shown: &&ShownImage| shown.fit == Fit::Contain && !self.paints_box(node);
        let size = shown.filter(is_bare).and_then(|shown| shown.image_size);
        size.map_or(frame, |size| contained(frame, size))
    }

    pub(super) fn is_whole_in_a_box(&self, node: usize) -> bool {
        let shown = self.pictures.of_node[node];
        let shown = shown.and_then(|index| self.pictures.shown[index].as_ref());
        let is_whole = shown.is_some_and(|shown| shown.fit == Fit::Contain);
        is_whole && self.paints_box(node)
    }

    fn paints_box(&self, node: usize) -> bool {
        self.boxes.quads[node].is_some() && !self.boxes.styles[node].is_transparent()
    }

    pub(super) fn size_of_picture(&self, node: usize) -> Option<[f32; 2]> {
        let shown = self.pictures.shown[self.pictures.of_node[node]?].as_ref();
        shown?.image_size
    }

    pub(super) fn remove_picture(&mut self, scene: &mut Scene, node: usize) {
        let Some(index) = self.pictures.of_node[node].take() else {
            return;
        };
        let Some(shown) = self.pictures.shown[index].take() else {
            return;
        };
        if let Some(mark) = shown.mark {
            mark.remove_from(&mut scene[shown.layer]);
        }
        for key in [&shown.key, &shown.last].into_iter().flatten() {
            self.pictures.decoded.release(scene, key, node);
        }
        self.pictures.free.push(index);
        self.leave_layer(scene, shown.layer);
    }
}

pub(super) fn contained(frame: Rect, [across, down]: [f32; 2]) -> Rect {
    let ratio = f32::min(frame.w / across, frame.h / down);
    let (w, h) = (across * ratio, down * ratio);
    let x = frame.x + (frame.w - w) / 2.0;
    let y = frame.y + (frame.h - h) / 2.0;
    Rect::new(x, y, w, h)
}

fn fitted(
    frame: Rect,
    [width, height]: [u32; 2],
    fit: Fit,
    (radius, corners): (f32, Corners),
    image: ImageId,
) -> (Rect, ImageStyle) {
    let (across, down) = (width as f32, height as f32);
    let whole = [0, 0, width as u16, height as u16];
    let (rect, source) = match fit {
        Fit::Fill => (frame, whole),
        Fit::Contain => (contained(frame, [across, down]), whole),
        Fit::Cover => {
            let ratio = f32::max(frame.w / across, frame.h / down);
            let (w, h) = (
                (frame.w / ratio).round().clamp(1.0, across),
                (frame.h / ratio).round().clamp(1.0, down),
            );
            let x = ((across - w) / 2.0).round();
            let y = ((down - h) / 2.0).round();
            (frame, [x as u16, y as u16, w as u16, h as u16])
        }
    };
    let style = ImageStyle::new(image.slot(), source).radius(radius);
    let style = style.corners(corners);
    match fit {
        Fit::Fill => (rect, style),
        Fit::Contain | Fit::Cover => (rect, style.keeps_proportions()),
    }
}

pub(crate) fn set_waker(waker: Waker) {
    with(|host| host.pictures.waker = Some(waker));
}
