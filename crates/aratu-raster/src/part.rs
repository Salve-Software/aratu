//! Some layers of a scene: drawn into a surface, or looked at without drawing.

use aratu_scene::{Placement, QuadKind, QuadStyle, Rect, Rgba};

use crate::blend::{pack, premultiplied};
use crate::boxes;
use crate::canvas::{Area, Canvas, Surface};
use crate::mapping::Mapping;
use crate::pen::Pen;
use crate::raster::{Raster, is_empty, painted_by_box, painted_by_texture};
use crate::textures::Texels;

/// Layers to draw, back to front, each with a place in a space of their own. The surface starts at
/// the pixel `corner` of it, and only `area` is drawn again.
pub struct Part<'a> {
    pub layers: &'a [(u32, Placement)],
    pub clear: Rgba,
    pub corner: [i32; 2],
    pub area: Area,
}

/// What layers show in an area: nothing, one color all over it, or anything else in a part of it.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Nothing,
    Plain(Rgba),
    Painted { area: Area, is_opaque: bool },
}

// What an area shows, and the first box to draw for it: a box that covers it all hides the others.
struct Glance {
    painted: Area,
    plain: Option<Rgba>,
    clear: Rgba,
    is_covered: bool,
    first: (usize, u32),
}

impl Glance {
    fn add(&mut self, painted: Area) {
        if !painted.is_empty() {
            self.painted = self.painted.around(&painted);
            self.plain = None;
        }
    }

    fn add_cover(&mut self, area: &Area, color: Rgba) {
        let is_first = self.painted.is_empty();
        self.painted = area.clone();
        self.plain = is_first.then_some(color);
    }

    fn start_at(&mut self, area: &Area, first: (usize, u32), clear: Option<Rgba>) {
        self.painted = area.clone();
        self.plain = clear;
        self.clear = clear.unwrap_or(self.clear);
        self.is_covered = true;
        self.first = first;
    }

    fn content(self, area: &Area) -> Content {
        let is_over_color = self.clear.0[3] > 0 && !self.is_covered;
        let whole = |is_opaque| Content::Painted {
            area: area.clone(),
            is_opaque,
        };
        match self.plain {
            Some(color) if color.0[3] == u8::MAX || !is_over_color => Content::Plain(color),
            None if self.painted.is_empty() && is_over_color => Content::Plain(self.clear),
            None if self.painted.is_empty() => Content::Nothing,
            _ if is_over_color => whole(self.clear.0[3] == u8::MAX),
            _ if self.is_covered => whole(true),
            _ => Content::Painted {
                area: self.painted,
                is_opaque: false,
            },
        }
    }
}

fn clip_of(place: &Placement, scale: f32, area: &Area) -> Option<Area> {
    let edge = |side: f32| (side * scale).round() as i32;
    let clip = place.clip.map_or_else(
        || area.clone(),
        |Rect { x, y, w, h }| {
            let clip = Area {
                across: edge(x)..edge(x + w),
                down: edge(y)..edge(y + h),
            };
            clip.within(area)
        },
    );
    (place.opacity > 0.0 && !clip.is_empty()).then_some(clip)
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
    fn glance(&self, layers: &[(u32, Placement)], area: &Area, clear: Rgba) -> Glance {
        let mut glance = Glance {
            painted: Area::EMPTY,
            plain: None,
            clear,
            is_covered: false,
            first: (0, 0),
        };
        for (at, (index, place)) in layers.iter().enumerate() {
            let (layer, scale) = (self.scene.layer(*index), self.scale());
            let Some(clip) = clip_of(place, scale, area).filter(|_| !is_empty(layer)) else {
                continue;
            };
            let mapping = Mapping::new(place, scale, [0, 0]);
            let sight = sight_through(&clip, place, scale);
            let covers = |pixels: Area| clip == *area && pixels.within(area) == *area;
            self.plans[*index as usize].runs(0, sight, place, |_, _, slots| {
                for slot in slots {
                    let rect = layer.quads.rects()[slot as usize];
                    let style = &layer.quads.styles()[slot as usize];
                    let Some(painted) = painted_by_box(rect, style) else {
                        continue;
                    };
                    let color = is_one_color(style).then_some(style.fill);
                    if covers(boxes::pixels_hidden_by(rect, style, mapping)) {
                        let first = slot + u32::from(color.is_some());
                        glance.start_at(area, (at, first), color);
                    } else if let Some(color) = color
                        && covers(boxes::pixels_filled_if_square(rect, style, mapping))
                    {
                        glance.add_cover(area, faded(color, place.opacity));
                    } else {
                        glance.add(
                            mapping
                                .area_touched(mapping.stretched(painted))
                                .within(&clip),
                        );
                    }
                }
            });
            for rect in painted_in(layer.pictures.rects(), &sight) {
                glance.add(mapping.area_touched(mapping.stretched(*rect)).within(&clip));
            }
            for rect in painted_in(layer.glyphs.rects(), &sight) {
                glance.add(mapping.area_touched(*rect).within(&clip));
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
    fn area_to_draw(&self, (index, place): (u32, &Placement), area: &Area) -> Option<Area> {
        let clip = clip_of(place, self.scale(), area)?;
        if place.opacity >= 1.0 {
            return (!is_empty(self.scene.layer(index))).then_some(clip);
        }
        let clip = clip.within(&self.area_reached(self.bounds(index)?, place));
        (!clip.is_empty()).then_some(clip)
    }

    /// Returns what a part shows in its area, without drawing it.
    pub fn content(&self, part: &Part<'_>) -> Content {
        let glance = self.glance(part.layers, &part.area, part.clear);
        glance.content(&part.area)
    }

    /// Draws a part.
    pub fn draw_part(&mut self, surface: &mut impl Surface, part: &Part<'_>) {
        let glance = self.glance(part.layers, &part.area, part.clear);
        let [left, top] = part.corner;
        let area = part.area.moved([-left, -top]);
        let mut canvas = Canvas::new(surface);
        canvas.fill(&area, pack(premultiplied(glance.clear, 1.0)));
        let mut masks = std::mem::take(&mut self.masks);
        let mut pen = Pen {
            canvas,
            corner: part.corner,
            scale: self.scale(),
            atlas: Texels::of_letters(self.scene.atlas()),
            images: &self.scene,
            masks: &mut masks,
        };
        let layers = part.layers.iter().enumerate().skip(glance.first.0);
        for (at, (index, place)) in layers {
            let (layer, plan) = (self.scene.layer(*index), &self.plans[*index as usize]);
            let from = if at == glance.first.0 {
                glance.first.1
            } else {
                0
            };
            if let Some(area) = self.area_to_draw((*index, place), &part.area) {
                pen.draw_layer((layer, plan), place, &area, from);
            }
            let hole = layer.native_view;
            let hole = hole.filter(|view| self.holes.contains(&view.number));
            let clip = clip_of(place, pen.scale, &part.area);
            if let (Some(view), Some(clip)) = (hole, clip) {
                pen.cut_hole(&layer.quads, place, &clip, view.slot as usize);
            }
        }
        self.masks = masks;
    }
}
