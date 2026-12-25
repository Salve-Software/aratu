//! Some layers of a scene: drawn into a surface, or looked at without drawing.

use aratu_scene::{Clip, LayerId, MaskPart, Placement, QuadKind, QuadStyle, Rect, Rgba};

use crate::blend::{pack, premultiplied};
use crate::boxes;
use crate::canvas::{Area, Canvas};
use crate::corners::{Kept, areas_cut_by};
use crate::mapping::Mapping;
use crate::pen::Pen;
use crate::raster::{Raster, is_empty, painted_by_box, painted_by_texture};
use crate::shadows::ShadowMasks;
use crate::textures::Texels;

/// Layers to draw, back to front, each with a place in a space of their own. What is seen through a
/// mask is drawn whole if no layer of its shape is among them.
pub struct Part<'a> {
    pub layers: &'a [(u32, Placement)],
    pub clear: Rgba,
    /// The mask that this goes over, whose shape is among the layers: the others are what is behind
    /// it, and they are drawn as much as the shape is clear.
    pub over: Option<LayerId>,
    /// The pixel of their space that the surface starts at.
    pub corner: [i32; 2],
    /// The only pixels to draw again.
    pub area: Area,
}

/// What layers show: nothing, one color all over an area, or anything else in it. The rest is clear.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Nothing,
    Plain { area: Area, color: Rgba },
    Painted { area: Area, is_opaque: bool },
}

// The layers of an area as far as they were looked at. Nothing before `first` shows, and `ground` is
// where that box puts one color. `hidden` is the most that one box hides all under it.
pub(crate) struct Glance {
    pub(crate) painted: Area,
    pub(crate) hidden: Area,
    pub(crate) plain: Option<Rgba>,
    is_opaque: bool,
    first: (usize, u32),
    ground: Option<(Area, Rgba)>,
}

impl Glance {
    const NOTHING: Self = Self {
        painted: Area::EMPTY,
        hidden: Area::EMPTY,
        plain: None,
        is_opaque: false,
        first: (0, 0),
        ground: None,
    };

    fn add(&mut self, touched: &Area) {
        if !touched.is_empty() {
            self.is_opaque &= self.painted.has(touched);
            self.painted = self.painted.around(touched);
            self.plain = None;
        }
    }

    fn start_at(&mut self, first: (usize, u32), area: Area, color: Option<Rgba>) {
        *self = Self {
            hidden: std::mem::replace(&mut self.hidden, Area::EMPTY),
            plain: color,
            is_opaque: true,
            first,
            ground: color.map(|color| (area.clone(), color)),
            painted: area,
        };
    }

    fn note_hidden(&mut self, area: &Area) {
        if area.pixels() > self.hidden.pixels() {
            self.hidden = area.clone();
        }
    }
}

fn clip_of(place: &Placement, scale: f32, area: &Area) -> Option<Area> {
    let edge = |side: f32| (side * scale).round() as i32;
    let clip = place.clip.map_or_else(
        || area.clone(),
        |clip| {
            let Rect { x, y, w, h } = clip.rect;
            let clip = Area {
                across: edge(x)..edge(x + w),
                down: edge(y)..edge(y + h),
            };
            clip.within(area)
        },
    );
    (place.opacity > 0.0 && !clip.is_empty()).then_some(clip)
}

fn has_round_corner_in(place: &Placement, scale: f32, area: &Area) -> bool {
    let clip = place.clip.filter(Clip::is_round);
    clip.is_some_and(|clip| areas_cut_by(clip, scale).any(|cut| !cut.within(area).is_empty()))
}

pub(crate) fn sight_through(clip: &Area, place: &Placement, scale: f32) -> Rect {
    let ([x, y], [width, height]) = (clip.origin(), clip.size());
    let [x, y] = [x, y].map(|side| (side as f32 - 1.0) / scale);
    let [w, h] = [width, height].map(|side| (side as f32 + 2.0) / scale);
    let seen = (place.transform.bounds_before(Rect { x, y, w, h })).unwrap_or_default();
    let ([x, y], [wider, taller]) = (place.offset, place.stretch.map(|by| by.max(0.0)));
    Rect {
        x: seen.x - x - wider,
        y: seen.y - y - taller,
        w: seen.w + wider,
        h: seen.h + taller,
    }
}

pub(crate) fn paints_in(rect: &Rect, sight: &Rect) -> bool {
    painted_by_texture(*rect).is_some()
        && rect.x < sight.x + sight.w
        && rect.x + rect.w > sight.x
        && rect.y < sight.y + sight.h
        && rect.y + rect.h > sight.y
}

fn painted_in<'a>(rects: &'a [Rect], sight: &'a Rect) -> impl Iterator<Item = &'a Rect> {
    rects.iter().filter(|rect| paints_in(rect, sight))
}

fn faded(color: Rgba, opacity: f32) -> Rgba {
    color.with_opacity(f32::from(color.0[3]) / 255.0 * opacity)
}

fn is_one_color(style: &QuadStyle) -> bool {
    style.kind() == QuadKind::Box && style.border_width() <= 0.0
}

impl Raster {
    pub(crate) fn glance(
        &self,
        layers: &[(u32, Placement)],
        outer: Option<MaskPart>,
        area: &Area,
    ) -> Glance {
        let (mut glance, shapes) = (Glance::NOTHING, self.shapes_among(layers, outer));
        for (at, (index, place)) in layers.iter().enumerate() {
            let (layer, scale) = (self.scene.layer(*index), self.scale());
            let mask = self.cut_inside(*index, outer, &shapes);
            if mask.is_some_and(|mask| mask.is_shape) {
                continue;
            }
            let Some(clip) = clip_of(place, scale, area).filter(|_| !is_empty(layer)) else {
                continue;
            };
            let is_cut = mask.is_some() || has_round_corner_in(place, scale, &clip);
            let mapping = Mapping::new(place, scale, [0, 0]);
            let sight = sight_through(&clip, place, scale);
            let touched_by = |rect: Rect| mapping.area_touched(rect).within(&clip);
            self.plans[*index as usize].runs(0, sight, place, |_, _, slots| {
                for slot in slots {
                    let rect = layer.quads.rects()[slot as usize];
                    let style = &layer.quads.styles()[slot as usize];
                    let Some(painted) = painted_by_box(rect, style) else {
                        continue;
                    };
                    let touched = touched_by(mapping.stretched(painted));
                    let color = is_one_color(style).then_some(style.fill);
                    let hidden = if is_cut {
                        Area::EMPTY
                    } else {
                        boxes::pixels_hidden_by(rect, style, mapping).within(&clip)
                    };
                    glance.note_hidden(&hidden);
                    if !touched.is_empty() && hidden.has(&touched) && hidden.has(&glance.painted) {
                        glance.start_at((at, slot), touched, color);
                        continue;
                    }
                    let is_alone = glance.painted.is_empty()
                        && !is_cut
                        && boxes::pixels_filled_if_square(rect, style, mapping).has(&touched);
                    glance.add(&touched);
                    if is_alone {
                        glance.plain = color.map(|color| faded(color, place.opacity));
                    }
                }
            });
            for rects in [layer.pictures.rects(), layer.glyphs.rects()] {
                for rect in painted_in(rects, &sight) {
                    glance.add(&touched_by(mapping.stretched(*rect)));
                }
            }
        }
        glance
    }

    /// Returns the bounds of what a layer paints, in its own points, or `None` when it paints
    /// nothing.
    pub fn bounds(&self, index: u32) -> Option<Rect> {
        let layer = self.scene.layer(index);
        let boxes = layer.quads.rects().iter().zip(layer.quads.styles());
        let boxes = boxes.filter_map(|(rect, style)| painted_by_box(*rect, style));
        let textured = layer.pictures.rects().iter().chain(layer.glyphs.rects());
        let painted = boxes.chain(textured.filter_map(|rect| painted_by_texture(*rect)));
        painted.reduce(|bounds, rect| {
            let [x, y] = [bounds.x.min(rect.x), bounds.y.min(rect.y)];
            let right = (bounds.x + bounds.w).max(rect.x + rect.w);
            let bottom = (bounds.y + bounds.h).max(rect.y + rect.h);
            Rect::new(x, y, right - x, bottom - y)
        })
    }

    /// Returns the pixels that something at `rect` of a layer may reach, when the layer goes to
    /// `place`. The clip of the layer does not count.
    pub fn area_reached(&self, rect: Rect, place: &Placement) -> Area {
        let [wider, taller] = place.stretch.map(|by| by.max(0.0));
        let rect = Rect::new(rect.x, rect.y, rect.w + wider, rect.h + taller);
        Mapping::new(place, self.scale(), [0, 0]).area_touched(rect)
    }

    // A faded layer is drawn apart first, which takes as long as the area is large.
    pub(crate) fn area_to_draw(
        &self,
        (index, place): (u32, &Placement),
        area: &Area,
    ) -> Option<Area> {
        let clip = clip_of(place, self.scale(), area)?;
        if place.opacity >= 1.0 {
            return (!is_empty(self.scene.layer(index))).then_some(clip);
        }
        let clip = clip.within(&self.area_reached(self.bounds(index)?, place));
        (!clip.is_empty()).then_some(clip)
    }

    /// Returns the first of the layers that shows something in an area: those before it are hidden.
    pub fn lowest_seen(&self, layers: &[(u32, Placement)], area: &Area) -> usize {
        let (first, _) = self.glance(layers, None, area).first;
        first
    }

    /// Returns what layers show in an area, without drawing them.
    pub fn content(&self, layers: &[(u32, Placement)], area: &Area) -> Content {
        self.content_inside(layers, None, area)
    }

    pub(crate) fn content_inside(
        &self,
        layers: &[(u32, Placement)],
        outer: Option<MaskPart>,
        area: &Area,
    ) -> Content {
        let Glance {
            painted: area,
            plain,
            is_opaque,
            ..
        } = self.glance(layers, outer, area);
        match plain {
            _ if area.is_empty() => Content::Nothing,
            Some(color) => Content::Plain { area, color },
            None => Content::Painted { area, is_opaque },
        }
    }

    pub(crate) fn draw_part(&self, canvas: Canvas<'_>, part: &Part<'_>, masks: &mut ShadowMasks) {
        let mut pen = Pen {
            canvas,
            corner: part.corner,
            scale: self.scale(),
            atlas: Texels::Letters(self.scene.atlas()),
            images: &self.scene,
            masks,
        };
        match part.over {
            Some(base) => self.draw_over_mask(&mut pen, part, base),
            None => self.draw_part_with(&mut pen, part),
        }
    }

    pub(crate) fn draw_part_with(&self, pen: &mut Pen<'_>, part: &Part<'_>) {
        let glance = self.glance(part.layers, None, &part.area);
        let (first_layer, first_slot) = glance.first;
        let (clear, first_slot) = match glance.ground {
            Some((area, color)) if area == part.area => (color, first_slot + 1),
            _ => (part.clear, first_slot),
        };
        let area = pen.in_surface(&part.area);
        pen.canvas.fill(&area, pack(premultiplied(clear, 1.0)));
        let layers = &part.layers[first_layer..];
        self.draw_layers(pen, layers, None, &part.area, first_slot);
    }

    pub(crate) fn draw_layer(
        &self,
        pen: &mut Pen<'_>,
        (index, place): &(u32, Placement),
        area: &Area,
        from: u32,
    ) {
        let Some(clip) = clip_of(place, pen.scale, area) else {
            return;
        };
        let (layer, plan) = (self.scene.layer(*index), &self.plans[*index as usize]);
        let there = (pen.corner, &clip);
        let corners = Kept::from(&mut pen.canvas, place.clip, pen.scale, there);
        if let Some(area) = self.area_to_draw((*index, place), area) {
            pen.draw_layer((layer, plan), place, &area, from);
        }
        let hole = layer.native_view;
        if let Some(view) = hole.filter(|view| self.holes.contains(&view.number)) {
            pen.cut_hole(&layer.quads, place, &clip, view.slot as usize);
        }
        if let Some(corners) = corners {
            corners.put_back(&mut pen.canvas, pen.corner);
        }
    }
}
