//! What layers show in an area, found without drawing them.

use aratu_render::LayerMirror;
use aratu_scene::{MaskPart, Placement, QuadKind, QuadStyle, Rect, Rgba};

use crate::boxes;
use crate::canvas::Area;
use crate::mapping::Mapping;
use crate::part::{clip_of, has_round_corner_in, paints_in, reaches_into, sight_through};
use crate::raster::{LayerPlan, Raster, is_empty, painted_by_box};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Question {
    WhatShows,
    WhereToStart,
    WhatIsHidden,
}

// The layers of an area as far as they were looked at. Nothing before `first` shows, and `ground` is
// where that box puts one color. `hidden` is the most that one box hides all under it. Where to start
// is told from the bounds of pages: `painted` may be too large then, and what is hidden be drawn.
pub(crate) struct Glance {
    pub(crate) painted: Area,
    pub(crate) hidden: Area,
    pub(crate) plain: Option<Rgba>,
    pub(crate) is_opaque: bool,
    pub(crate) first: (usize, u32),
    pub(crate) ground: Option<(Area, Rgba)>,
    question: Question,
}

impl Glance {
    fn new(question: Question) -> Self {
        Self {
            painted: Area::EMPTY,
            hidden: Area::EMPTY,
            plain: None,
            is_opaque: false,
            first: (0, 0),
            ground: None,
            question,
        }
    }

    fn add(&mut self, touched: &Area) {
        if !touched.is_empty() {
            self.is_opaque &= self.painted.has(touched);
            self.painted = self.painted.around(touched);
            self.plain = None;
        }
    }

    fn start_at(&mut self, first: (usize, u32), area: Area, color: Option<Rgba>) {
        self.plain = color;
        self.is_opaque = true;
        self.first = first;
        self.ground = color.map(|color| (area.clone(), color));
        self.painted = area;
    }

    fn note_hidden(&mut self, area: &Area) {
        if self.question == Question::WhatIsHidden && area.pixels() > self.hidden.pixels() {
            self.hidden = area.clone();
        }
    }

    fn may_be_hidden_in(&self, area: &Area) -> bool {
        self.question == Question::WhatIsHidden || area.has(&self.painted)
    }

    fn knows_all_in(&self, area: &Area) -> bool {
        self.plain.is_none() && self.painted.has(area) && !self.may_be_hidden_in(area)
    }
}

fn faded(color: Rgba, opacity: f32) -> Rgba {
    color.with_opacity(f32::from(color.0[3]) / 255.0 * opacity)
}

fn is_one_color(style: &QuadStyle) -> bool {
    style.kind() == QuadKind::Box && style.border_width() <= 0.0
}

// `is_cut` tells that a mask or a round corner cuts the layer, so that it hides nothing.
struct Seen<'a> {
    at: usize,
    layer: &'a LayerMirror,
    plan: &'a LayerPlan,
    opacity: f32,
    mapping: Mapping,
    clip: Area,
    sight: Rect,
    is_cut: bool,
}

impl Seen<'_> {
    fn reached_by(&self, rect: Rect) -> Area {
        self.mapping.area_touched(self.mapping.stretched(rect))
    }

    fn is_told_by(&self, page: &Area, glance: &Glance) -> bool {
        let is_shrunk = self.mapping.stretch.iter().any(|by| *by < 0.0);
        glance.question == Question::WhereToStart
            || self.mapping.is_upright() && !is_shrunk && self.clip.has(page)
    }

    fn look_at_boxes(&self, glance: &mut Glance) {
        let quads = &self.layer.quads;
        for (slots, bounds) in self.plan.boxes.pages_in(self.sight) {
            let whole = self.reached_by(bounds);
            let page = whole.within(&self.clip);
            if self.is_told_by(&whole, glance) && !glance.may_be_hidden_in(&page) {
                glance.add(&page);
                continue;
            }
            for slot in slots {
                if glance.knows_all_in(&page) {
                    break;
                }
                self.look_at_box(slot, (quads.rects()[slot], &quads.styles()[slot]), glance);
            }
        }
    }

    fn look_at_box(&self, slot: usize, (rect, style): (Rect, &QuadStyle), glance: &mut Glance) {
        let painted = painted_by_box(rect, style).filter(|it| reaches_into(it, &self.sight));
        let Some(painted) = painted else {
            return;
        };
        let touched = self.reached_by(painted).within(&self.clip);
        let color = is_one_color(style).then_some(style.fill);
        let hidden = if self.is_cut {
            Area::EMPTY
        } else {
            boxes::pixels_hidden_by(rect, style, self.mapping).within(&self.clip)
        };
        glance.note_hidden(&hidden);
        if !touched.is_empty() && hidden.has(&touched) && hidden.has(&glance.painted) {
            glance.start_at((self.at, slot as u32), touched, color);
            return;
        }
        let is_alone = glance.painted.is_empty()
            && !self.is_cut
            && boxes::pixels_filled_if_square(rect, style, self.mapping).has(&touched);
        glance.add(&touched);
        if is_alone {
            glance.plain = color.map(|color| faded(color, self.opacity));
        }
    }

    fn look_at_textures(&self, glance: &mut Glance) {
        let pictures = (&self.plan.pictures, self.layer.pictures.rects());
        let glyphs = (&self.plan.glyphs, self.layer.glyphs.rects());
        for (pages, rects) in [pictures, glyphs] {
            for (slots, bounds) in pages.in_sight(self.sight) {
                let whole = self.reached_by(bounds);
                let page = whole.within(&self.clip);
                if self.is_told_by(&whole, glance) {
                    glance.add(&page);
                    continue;
                }
                for rect in &rects[slots] {
                    if glance.knows_all_in(&page) {
                        break;
                    }
                    if paints_in(rect, &self.sight) {
                        glance.add(&self.reached_by(*rect).within(&self.clip));
                    }
                }
            }
        }
    }
}

impl Raster {
    pub(crate) fn glance(
        &self,
        layers: &[(u32, Placement)],
        outer: Option<MaskPart>,
        area: &Area,
        question: Question,
    ) -> Glance {
        let (mut glance, scale) = (Glance::new(question), self.scale());
        let shapes = self.shapes_among(layers, outer);
        for (at, (index, place)) in layers.iter().enumerate() {
            let layer = self.scene.layer(*index);
            let mask = self.cut_inside(*index, outer, &shapes);
            if mask.is_some_and(|mask| mask.is_shape) {
                continue;
            }
            let Some(clip) = clip_of(place, scale, area).filter(|_| !is_empty(layer)) else {
                continue;
            };
            let seen = Seen {
                at,
                layer,
                plan: &self.plans[*index as usize],
                opacity: place.opacity,
                mapping: Mapping::new(place, scale, [0, 0]),
                sight: sight_through(&clip, place, scale),
                is_cut: mask.is_some() || has_round_corner_in(place, scale, &clip),
                clip,
            };
            seen.look_at_boxes(&mut glance);
            seen.look_at_textures(&mut glance);
        }
        glance
    }
}
