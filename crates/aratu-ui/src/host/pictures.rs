//! The elements that show an image, and where each of them does.

pub(crate) mod ahead;
pub(crate) mod decoded;
mod downloads;
mod fitting;
pub(crate) mod loading;
mod moving;
mod shades;
mod shapes;
mod shelves;
pub(crate) mod states;
pub(crate) mod taped;

use std::rc::Rc;

use aratu_image::{Fit, Frame, OwnSize};
use aratu_reactive::{Signal, untrack};
use aratu_scene::{
    GlyphId, GlyphStyle, ImageId, ImageStyle, Layer, LayerId, PictureId, Radii, Rect, Rgba, Scene,
};
use aratu_vector::Rasterizer;

use super::Host;
use super::bindings::{Binding, ColorOf, first_color};
use super::culling::CulledItem;
use super::fields::field::FieldColors;
use super::flush::snap_from;
use super::places::Places;
use super::sketches::{LastSketch, part_of, radii_in};
use crate::element::live_drawing::LiveDrawing;
use crate::element::media::{ImageSource, ImageSpec, ImageState};
use crate::element::props::Prop;
use ahead::Preload;
use decoded::{DecodedImages, ImageKey, Texels};
use fitting::{fitted, may_leave_room, painted_in};
use shades::Shades;
use shapes::Shape;
use states::ToldState;

const LONGEST_SHAPE: f32 = 2_048.0;

pub(super) struct ShownImage {
    source: ImageSource,
    fit: Fit,
    pixels_per_point: f32,
    is_kept_loaded: bool,
    is_live: bool,
    tint: Option<Rgba>,
    layer: LayerId,
    pane: usize,
    key: Option<ImageKey>,
    last: Option<ImageKey>,
    density: f32,
    mark: Option<Mark>,
    shades: Option<Box<Shades>>,
    image: Option<ImageId>,
    image_size: Option<[f32; 2]>,
    told: Option<ToldState>,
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

    fn is_live(&self) -> bool {
        self.is_live && LiveDrawing::are_any()
    }

    fn own_size(&self) -> OwnSize {
        OwnSize::new(self.density, self.pixels_per_point)
    }

    fn frame_in(&self, frame: Rect, radii: Radii) -> Frame {
        let room = [frame.w * self.density, frame.h * self.density];
        let frame = Frame::new(room, self.fit).with_own_size(self.own_size());
        frame.rounded(radii.map(|radius| radius * self.density))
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
    pub(super) of_node: Places,
    pub(super) changed: Vec<usize>,
    pub(super) reframed: bool,
    pub(super) takes_decoded: bool,
    pub(super) shown: Vec<Option<ShownImage>>,
    pub(super) free: Vec<usize>,
    decoded: DecodedImages,
    pub(super) rasterizer: Rasterizer,
    pub(super) last_sketches: Vec<LastSketch>,
    pub(super) densities: Vec<(Signal<f32>, f32)>,
    states: Vec<(Signal<ImageState>, ImageState)>,
    preloads: Vec<Preload>,
}

impl Pictures {
    pub(super) fn are_awaited(&self) -> bool {
        self.decoded.are_awaited() || self.decoded.is_a_frame_late()
    }

    pub(super) fn forget_given_back(&mut self, scene: &mut Scene) {
        self.decoded.forget_given_back(scene);
    }

    pub(super) fn was_shown(&self, node: usize) -> bool {
        let shown = self
            .of_node
            .get(node)
            .and_then(|index| self.shown[index].as_ref());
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
        let is_live = spec.is_alike.is_some();
        let source = match spec.source {
            Prop::Fixed(source) => source,
            Prop::Reactive(read) => {
                let first = untrack(&read);
                bindings.push(Binding::Image(node, read, spec.is_alike));
                first
            }
        };
        let shown = ShownImage {
            source,
            fit: spec.fit,
            pixels_per_point: spec.pixels_per_point,
            is_kept_loaded: spec.is_kept_loaded,
            is_live,
            tint: first_color(node, ColorOf::Tint, spec.tint, bindings),
            layer,
            pane,
            key: None,
            last: None,
            density: 1.0,
            mark: None,
            shades: None,
            image: None,
            image_size: None,
            told: ToldState::new(node, spec.state, bindings),
        };
        let pictures = &mut self.pictures;
        let index = if let Some(index) = pictures.free.pop() {
            pictures.shown[index] = Some(shown);
            index
        } else {
            pictures.shown.push(Some(shown));
            pictures.shown.len() - 1
        };
        let reader = spec.reader.or(self.pictures.decoded.reader);
        self.pictures.decoded.reader = reader;
        self.pictures.of_node.set(node, index);
        self.track_item(pane, CulledItem::Image(node));
    }

    pub(super) fn change_picture(
        &mut self,
        node: usize,
        spec: ImageSpec,
        bindings: &mut Vec<Binding>,
    ) {
        let is_live = spec.is_alike.is_some();
        match spec.source {
            Prop::Fixed(source) => self.set_image(node, source),
            Prop::Reactive(read) => bindings.push(Binding::Image(node, read, spec.is_alike)),
        }
        let tint = first_color(node, ColorOf::Tint, spec.tint, bindings);
        let told = ToldState::new(node, spec.state, bindings);
        let shown = self
            .pictures
            .of_node
            .get(node)
            .and_then(|at| self.pictures.shown[at].as_mut());
        if let Some(shown) = shown {
            (shown.fit, shown.tint, shown.told) = (spec.fit, tint, told);
            shown.pixels_per_point = spec.pixels_per_point;
            shown.is_kept_loaded = spec.is_kept_loaded;
            shown.is_live = is_live;
            self.pictures.changed.push(node);
        }
    }

    pub(super) fn move_picture(
        &mut self,
        scene: &mut Scene,
        node: usize,
        layer: LayerId,
    ) -> Option<LayerId> {
        let shown = self.pictures.shown[self.pictures.of_node.get(node)?].as_mut()?;
        let from = std::mem::replace(&mut shown.layer, layer);
        if let Some(mark) = shown.mark.take() {
            mark.remove_from(&mut scene[from]);
        }
        if shown.is_live() {
            scene[from].set_shapes(None);
        }
        self.pending.unculled.push(CulledItem::Image(node));
        Some(from)
    }

    pub(super) fn set_pane_of_picture(&mut self, node: usize, pane: usize) {
        let shown = self
            .pictures
            .of_node
            .get(node)
            .map(|index| &mut self.pictures.shown[index]);
        if let Some(shown) = shown.and_then(Option::as_mut) {
            shown.pane = pane;
        }
    }

    pub(super) fn pane_of_image(&self, node: usize) -> Option<usize> {
        let shown = self.pictures.shown[self.pictures.of_node.get(node)?].as_ref()?;
        Some(shown.pane)
    }

    pub(super) fn layer_of_image(&self, node: usize) -> Option<LayerId> {
        let shown = self.pictures.shown[self.pictures.of_node.get(node)?].as_ref()?;
        Some(shown.layer)
    }

    pub(super) fn has_mark(&self, node: usize) -> bool {
        let index = self.pictures.of_node.get(node);
        let shown = index.and_then(|at| self.pictures.shown[at].as_ref());
        shown.is_some_and(|shown| shown.mark.is_some())
    }

    pub(super) fn is_canvas(&self, node: usize) -> bool {
        let index = self.pictures.of_node.get(node);
        let shown = index.and_then(|at| self.pictures.shown[at].as_ref());
        shown.is_some_and(|shown| matches!(shown.source, ImageSource::Drawing(_)))
    }

    // What is written on a canvas, which nothing but its pixels has otherwise.
    pub(super) fn texts_on(&self, node: usize) -> Vec<&str> {
        let index = self.pictures.of_node.get(node);
        let shown = index.and_then(|at| self.pictures.shown[at].as_ref());
        match shown.map(|shown| &shown.source) {
            Some(ImageSource::Drawing(sketch)) => sketch.drawing.texts(),
            _ => Vec::new(),
        }
    }

    pub(super) fn set_image(&mut self, node: usize, source: ImageSource) {
        self.end_track_of_shapes(node);
        let Some(index) = self.pictures.of_node.get(node) else {
            return;
        };
        let shown = self.pictures.shown[index].as_mut().expect("a shown image");
        if shown.source != source {
            shown.source = source;
            if let Some(told) = &mut shown.told {
                told.has_another_source = true;
            }
            self.pictures.changed.push(node);
        }
    }

    pub(super) fn set_tint(&mut self, node: usize, tint: Option<Rgba>) {
        if let Some(field) = self.fields.by_node.get_mut(&node) {
            field.recolor(FieldColors {
                tint,
                ..field.colors
            });
            return self.fields_changed();
        }
        let shown = self
            .pictures
            .of_node
            .get(node)
            .and_then(|at| self.pictures.shown[at].as_mut());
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
        let Some(index) = self.pictures.of_node.get(node) else {
            return;
        };
        let frame = self.nodes.frames[node];
        let radii = self.radii_of(node);
        let blurs = self.blurs_of_shape(node);
        let shown = self.pictures.shown[index].as_ref().expect("a shown image");
        let (is_live, layer) = (shown.is_live(), shown.layer);
        let sketch = match &shown.source {
            ImageSource::Drawing(sketch) if is_live => Some(sketch.clone()),
            _ => None,
        };
        let shapes = sketch.and_then(|sketch| self.shapes_in_place_of_a_picture(node, &sketch));
        let shown = self.pictures.shown[index].as_mut().expect("a shown image");
        let mut density = scale * detail;
        if shown.is_shape() {
            density = density.min(LONGEST_SHAPE / frame.w.max(frame.h).max(1.0));
        }
        shown.density = density;
        let is_needed = (near || shown.is_kept_loaded) && shapes.is_none();
        let is_wanted = is_needed && frame.w > 0.0 && frame.h > 0.0;
        let mut wanted = is_wanted.then(|| ImageKey::new(shown, frame, radii, &blurs));
        if shown.key != wanted {
            wanted = wanted.map(|key| self.pictures.decoded.with_all_pixels_or(scene, key));
        }
        let is_asked_again = shown.told.as_mut().is_some_and(ToldState::take_question);
        if shown.key != wanted && !self.repaint(scene, node, wanted.as_ref()) {
            let shown = self.pictures.shown[index].as_mut().expect("a shown image");
            let (now, last) = (shown.key.take(), shown.last.take());
            let (mut stays, mut leaves) = (None, None);
            for key in [now, last].into_iter().flatten() {
                let is_same = wanted
                    .as_ref()
                    .is_some_and(|wanted| wanted.has_origin_of(&key));
                let decoded = &mut self.pictures.decoded;
                if stays.is_none() && is_same && decoded.is_ready(&key) {
                    stays = Some(key);
                } else if is_same && decoded.is_asked_for(&key) {
                    leaves = Some(key);
                } else {
                    decoded.release(scene, &key, node);
                }
            }
            if let Some(key) = &wanted {
                self.acquire(scene, key, node);
                let decoded = &mut self.pictures.decoded;
                if stays.is_none() && !decoded.is_ready(key) {
                    let other = decoded.other_size_of(key, scene);
                    stays = other.filter(|other| decoded.join(scene, other, node));
                }
            }
            if let Some(key) = leaves {
                self.pictures.decoded.release(scene, &key, node);
            }
            if let Some(shown) = self.pictures.shown[index].as_mut() {
                (shown.key, shown.last) = (wanted, stays);
            }
        }
        if is_asked_again {
            self.load_again(scene, node);
        }
        self.show_picture(scene, node, scale);
        if is_live {
            scene[layer].set_shapes(shapes);
        }
    }

    fn show_picture(&mut self, scene: &mut Scene, node: usize, scale: f32) {
        let Some(index) = self.pictures.of_node.get(node) else {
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
        let is_there = ready.is_some();
        let casts_shape = shown.shades.is_some() || self.nodes.noted[node];
        let shades = key.as_ref().filter(|_| casts_shape);
        let shades = shades.map(|key| pictures.decoded.shades(key).to_vec());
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
            self.note_size_of_image(node, Some(*size));
        } else if !is_there {
            self.note_size_of_image(node, None);
        }
        let frame = self.nodes.frames[node];
        let placed = placed.filter(|_| frame.w > 0.0 && frame.h > 0.0);
        if casts_shape {
            let under = placed.as_ref().map(|(_, rect, _)| *rect);
            self.show_shades(scene, node, (under, shades.unwrap_or_default()));
        }
        let shown = self.pictures.shown[index].as_mut().expect("a shown image");
        let is_other = std::mem::replace(&mut shown.image, image) != image;
        let layer = &mut scene[shown.layer];
        shown.put(layer, placed.map(|(_, rect, look)| (rect, look)), is_other);
        self.pictures.note_state(index, is_there);
    }

    fn picture_of(
        &self,
        scene: &Scene,
        (node, index): (usize, usize),
        id: ImageId,
        scale: f32,
    ) -> Option<([f32; 2], Rect, Look)> {
        let image = scene.images.get(id)?;
        let texels = [image.width(), image.height()];
        let shown = self.pictures.shown[index].as_ref()?;
        let decoded = &self.pictures.decoded;
        let part = shown.key.as_ref().and_then(|key| decoded.part(key));
        let (frame, look) = (self.nodes.frames[node], self.look_of(node));
        let radii = look.radii();
        let radii = part.map_or(radii, |part| radii_in(frame, part, radii));
        let fit = part.map_or(shown.fit, |_| Fit::Fill);
        let frame = part.map_or(frame, |part| part_of(frame, part));
        let size = match fit {
            Fit::Center => {
                let key = shown.last.as_ref().or(shown.key.as_ref());
                let points = key.and_then(|key| decoded.points(key));
                points.unwrap_or_else(|| shown.own_size().points(texels))
            }
            Fit::Cover | Fit::Contain | Fit::Fill => texels.map(|side| side as f32),
        };
        let (rect, style) = fitted(frame, (id, texels), size, fit, radii);
        let rect = snap_from(self.panes.corner_of(shown.layer), rect, scale);
        Some((size, rect, Look::Picture(style)))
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
        let whole = painted_in(frame, size, shown.fit);
        let mut rect = snap_from(self.panes.corner_of(shown.layer), whole, scale);
        if is_exact {
            [rect.w, rect.h] = [width, height].map(|side| f32::from(side) / shown.density);
        }
        let color = shown.tint.unwrap_or(Rgba::BLACK);
        let style = GlyphStyle::new(x, y, width, height, color);
        Some((size, rect, Look::Glyph(style)))
    }

    // One that is asked for and not there leaves no trace of the one before. One out of sight stays.
    fn note_size_of_image(&mut self, node: usize, size: Option<[f32; 2]>) {
        let clips = self.clips(node);
        let index = self.pictures.of_node.get(node);
        let shown = index.and_then(|at| self.pictures.shown[at].as_mut());
        let Some(shown) = shown.filter(|shown| size.is_some() || shown.key.is_some()) else {
            return;
        };
        let is_other = std::mem::replace(&mut shown.image_size, size) != size;
        self.pictures.reframed |= is_other && clips && may_leave_room(shown.fit);
    }

    pub(super) fn painted_frame(&self, node: usize) -> Rect {
        let frame = self.nodes.frames[node];
        let shown = self.pictures.of_node.get(node);
        let shown = shown.and_then(|index| self.pictures.shown[index].as_ref());
        let shown = shown.filter(|_| !self.paints_box(node));
        let size = shown.and_then(|shown| Some((shown.image_size?, shown.fit)));
        size.map_or(frame, |(size, fit)| painted_in(frame, size, fit))
    }

    pub(super) fn is_apart_from_its_box(&self, node: usize) -> bool {
        let shown = self.pictures.of_node.get(node);
        let shown = shown.and_then(|index| self.pictures.shown[index].as_ref());
        let is_apart = shown.is_some_and(|shown| may_leave_room(shown.fit));
        is_apart && self.paints_box(node)
    }

    fn paints_box(&self, node: usize) -> bool {
        self.boxes.quads[node].is_some() && !self.boxes.styles[node].is_transparent()
    }

    pub(super) fn picture_in(&self, node: usize, frame: Rect) -> Option<Rect> {
        let shown = self.pictures.shown[self.pictures.of_node.get(node)?].as_ref()?;
        Some(painted_in(frame, shown.image_size?, shown.fit))
    }

    pub(super) fn remove_picture(&mut self, scene: &mut Scene, node: usize) {
        self.forget_shades(scene, node);
        let Some(index) = self.pictures.of_node.take(node) else {
            return;
        };
        let Some(shown) = self.pictures.shown[index].take() else {
            return;
        };
        if let Some(mark) = shown.mark {
            mark.remove_from(&mut scene[shown.layer]);
        }
        if shown.is_live() {
            scene[shown.layer].set_shapes(None);
            self.motions.drawings.forget(node);
        }
        for key in [&shown.key, &shown.last].into_iter().flatten() {
            self.pictures.decoded.release(scene, key, node);
        }
        self.pictures.free.push(index);
        self.leave_layer(scene, shown.layer);
    }
}
