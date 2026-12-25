//! What is seen through masks. A list under one with soft ends goes on being moved by the
//! compositor, whole, and over the soft parts goes a drawing of what is behind the mask, as much as
//! the mask is clear: together they look as the list through it. All other masks are drawn with what
//! is seen through them, in one group, as if it were one layer in the place of the mask.

use aratu_raster::Area;
use aratu_scene::{LayerId, MaskPart, Placement, Rect};

use super::{Arrangement, Fade, Lead};
use crate::motion::Extent;
use crate::view::{View, pixels_of};

type Member = (u32, Placement);

const LARGEST_SOFT_PART: u64 = 2;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Cover {
    pub(crate) base: LayerId,
    pub(crate) parts: [Area; 4],
}

struct Mask<'a> {
    base: LayerId,
    outer: Option<MaskPart>,
    place: Placement,
    bounds: Rect,
    layers: &'a [Member],
}

impl Arrangement {
    pub(super) fn add_layers_and_masks(&mut self, layers: &[Member], view: &View<'_>) {
        self.add_runs(layers, None, view);
    }

    fn add_runs(&mut self, layers: &[Member], outer: Option<MaskPart>, view: &View<'_>) {
        let scene = view.raster.scene();
        let mask_of = |(index, _): &Member| {
            let part = scene.mask_inside(*index, outer);
            part.map(|part| part.base)
        };
        let mut start = 0;
        for run in layers.chunk_by(|one, other| mask_of(one) == mask_of(other)) {
            let below = &layers[..start];
            start += run.len();
            let Some(base) = mask_of(&run[0]) else {
                for layer in run {
                    self.add_layer(layer, view);
                }
                continue;
            };
            let Some(mask) = self.mask_in_sight(base, (run, outer), view) else {
                continue;
            };
            if outer.is_none() && mask.is_to_be_covered(view) {
                self.add_covered(&mask, below, view);
            } else {
                self.add_as_one_layer(&mask, view);
            }
        }
    }

    fn mask_in_sight<'a>(
        &mut self,
        base: LayerId,
        (layers, outer): (&'a [Member], Option<MaskPart>),
        view: &View<'_>,
    ) -> Option<Mask<'a>> {
        let scene = view.raster.scene();
        let place = scene.layer(base.index() as u32).place;
        let bounds = bounds_in_points_of_base(&place, view)?;
        let shape = layers.iter().filter(|(index, place)| {
            let part = scene.mask_inside(*index, outer);
            place.opacity > 0.0 && part.is_some_and(|part| part.is_shape)
        });
        let mut shape = shape.map(|(index, _)| *index);
        let is_empty = !shape.any(|index| self.bounds_of(index, view).is_some());
        (!is_empty).then_some(Mask {
            base,
            outer,
            place,
            bounds,
            layers,
        })
    }

    fn add_as_one_layer(&mut self, mask: &Mask<'_>, view: &View<'_>) {
        let areas = mask.layers.iter();
        let areas = areas.map(|(layer, _)| self.content(*layer).area_changed);
        let area_changed: f32 = areas.sum();
        if let Some(lead) = self.lead_of_mask(mask, area_changed, view) {
            self.start_group_unless_last(lead, view);
            self.join_masked(mask, view);
        }
    }

    fn join_masked(&mut self, mask: &Mask<'_>, view: &View<'_>) {
        for layer in mask.layers {
            let is_shape = mask.is_shape(layer, view);
            let fade = if is_shape {
                Fade::WithLeader
            } else {
                Fade::ByItself
            };
            self.join_in_place(layer, fade, view);
        }
    }

    fn lead_of_mask(
        &mut self,
        Mask {
            base,
            place,
            bounds,
            ..
        }: &Mask<'_>,
        area_changed: f32,
        view: &View<'_>,
    ) -> Option<Lead> {
        let extent = Extent::of_layer(*bounds, area_changed, place, view);
        self.lead_of((base.index() as u32, place), (*bounds, &extent), view)
    }

    fn join_in_place(&mut self, (index, place): &Member, fade: Fade, view: &View<'_>) {
        if place.opacity > 0.0 && self.bounds_of(*index, view).is_some() {
            self.motion(*index).place = *place;
            self.join_last_group(*index, fade, view);
        }
    }

    fn add_covered(&mut self, mask: &Mask<'_>, below: &[Member], view: &View<'_>) {
        let is_shape = |layer: &&Member| mask.is_shape(layer, view);
        let (shape, content): (Vec<Member>, Vec<Member>) = mask.layers.iter().partition(is_shape);
        let base = mask.base;
        let is_shape = false;
        self.add_runs(&content, Some(MaskPart { base, is_shape }), view);
        let Some(lead) = self.lead_of_mask(mask, 0.0, view) else {
            return;
        };
        let with = lead.leader();
        self.start_group(Lead::OverMask { base, with }, view);
        self.join_what_is_behind(mask, below, view);
        for layer in &shape {
            self.join_in_place(layer, Fade::WithLeader, view);
        }
        self.find_soft_parts(mask, view);
    }

    // Of the layers of another mask all have to join, or what it hides would show.
    fn join_what_is_behind(&mut self, mask: &Mask<'_>, below: &[Member], view: &View<'_>) {
        let area = mask.area(view).within(&view.window);
        let behind = &below[view.raster.lowest_seen(below, &area)..];
        for run in behind.chunk_by(|one, other| base_of(one, view) == base_of(other, view)) {
            if let Some(base) = base_of(&run[0], view) {
                if let Some(other) = self.mask_in_sight(base, (run, None), view) {
                    self.join_masked(&other, view);
                }
            } else {
                self.join_those_in(&area, run, view);
            }
        }
    }

    fn join_those_in(&mut self, area: &Area, layers: &[Member], view: &View<'_>) {
        for layer in layers {
            let bounds = self.bounds_of(layer.0, view);
            let shown = bounds.map(|bounds| view.shown(bounds, &layer.1).within(area));
            if shown.is_some_and(|shown| !shown.is_empty()) {
                self.join_in_place(layer, Fade::WithLeader, view);
            }
        }
    }

    fn find_soft_parts(&mut self, mask: &Mask<'_>, view: &View<'_>) {
        let Some(group) = self.groups.last_mut() else {
            return;
        };
        let members = &self.members[group.members.clone()];
        let base = mask.base.index() as u32;
        let own = members.iter().find(|(index, _)| *index == base);
        let place = own.map_or(mask.place, |(_, place)| *place);
        let area = view.reached(mask.bounds, &place);
        let opaque = view.raster.opaque_part_of_mask(mask.base, members, &area);
        group.over = Some(Cover {
            base: mask.base,
            parts: area.outside(&opaque),
        });
        group.content = area;
    }
}

impl Mask<'_> {
    fn area(&self, view: &View<'_>) -> Area {
        view.reached(self.bounds, &self.place)
    }

    fn is_shape(&self, (index, _): &Member, view: &View<'_>) -> bool {
        let part = view.raster.scene().mask_inside(*index, self.outer);
        part.is_some_and(|part| part.is_shape)
    }

    // One that fades would have what is behind it drawn again in each frame, all over it.
    fn is_to_be_covered(&self, view: &View<'_>) -> bool {
        let ahead = view.ahead(self.base.index() as u32);
        let mut places = ahead.iter().flatten().chain([&self.place]);
        if places.any(|place| place.opacity < 1.0) || !self.has_a_scroll_view(view) {
            return false;
        }
        let area = self.area(view);
        let opaque = view
            .raster
            .opaque_part_of_mask(self.base, self.layers, &area);
        opaque.pixels() * LARGEST_SOFT_PART >= area.pixels()
    }

    fn has_a_scroll_view(&self, view: &View<'_>) -> bool {
        let scene = view.raster.scene();
        let is_inside = |layer: LayerId| {
            let part = scene.mask_inside(layer.index() as u32, None);
            part.is_some_and(|part| part.base == self.base)
        };
        let mut views = self.layers.iter();
        views.any(|(index, _)| {
            let scroll_view = scene.layer(*index).scroll_view;
            scroll_view.is_some_and(|scroll_view| is_inside(scroll_view.base))
        })
    }
}

fn base_of((index, _): &Member, view: &View<'_>) -> Option<LayerId> {
    let part = view.raster.scene().mask_inside(*index, None);
    part.map(|part| part.base)
}

fn bounds_in_points_of_base(place: &Placement, view: &View<'_>) -> Option<Rect> {
    let [width, height] = view.window.size().map(|side| side as f32 / view.scale());
    let clip = place.clip_rect();
    let clip = clip.unwrap_or(Rect::new(0.0, 0.0, width, height));
    let is_empty = pixels_of(clip, view.scale()).is_empty() || place.opacity <= 0.0;
    let seen = place.transform.bounds_before(clip)?;
    let [x, y] = place.offset;
    (!is_empty).then(|| seen.at(seen.x - x, seen.y - y))
}
