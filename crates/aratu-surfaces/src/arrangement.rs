//! Which layers go together in a group, and where each group goes.

mod masked;

use std::ops::Range;

use aratu_raster::Area;
use aratu_scene::{Placement, Rect};

use crate::changes::Changes;
use crate::compositor::GroupPlace;
use crate::motion::{Extent, Motion};
use crate::space::{ClipOfLeader, Space};
use crate::view::{View, pixels_of};

const MOST_GROUPS: usize = 100;

// Layers that stay are told apart by the group that moves under them, if there is one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lead {
    Still { over: Option<Leader> },
    Moving(Leader),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Leader {
    Layer(u32),
    Scroll(u32),
}

#[derive(Clone, Debug)]
pub(crate) struct Span {
    pub(crate) lead: Lead,
    pub(crate) members: Range<usize>,
    pub(crate) content: Area,
    pub(crate) place: GroupPlace,
    pub(crate) scrolls: [bool; 2],
    clip_of_leader: Option<ClipOfLeader>,
}

#[derive(Clone, Default)]
struct Content {
    known_bounds: Option<Option<Rect>>,
    area_changed: f32,
}

#[derive(Default)]
pub(crate) struct Arrangement {
    contents: Vec<Content>,
    motions: Vec<Motion>,
    scrolls: Vec<(u32, Motion)>,
    pub(crate) members: Vec<(u32, Placement)>,
    pub(crate) groups: Vec<Span>,
}

impl Arrangement {
    pub(crate) fn update(&mut self, view: &View<'_>, changes: &Changes) {
        self.begin_frame(changes);
        self.start_group(Lead::Still { over: None }, view);
        let scene = view.raster.scene();
        if scene.has_masks() {
            let layers: Vec<_> = view.raster.layers().collect();
            let mask_of = |(index, _): &(u32, Placement)| {
                let part = scene.mask_inside(*index, None);
                part.map(|part| part.base)
            };
            for run in layers.chunk_by(|one, other| mask_of(one) == mask_of(other)) {
                match mask_of(&run[0]) {
                    Some(base) => self.add_masked(base, run, view),
                    None => run.iter().for_each(|layer| self.add_layer(layer, view)),
                }
            }
        } else {
            (view.raster.layers()).for_each(|layer| self.add_layer(&layer, view));
        }
        self.scrolls.retain(|(_, motion)| motion.is_seen);
    }

    fn add_layer(&mut self, (index, place): &(u32, Placement), view: &View<'_>) {
        if place.opacity <= 0.0 || place.transform.scale() <= 0.0 {
            return;
        }
        let Some(bounds) = self.bounds_of(*index, view) else {
            return;
        };
        let area_changed = self.content(*index).area_changed;
        let extent = Extent::of_layer(bounds, area_changed, place, view);
        if let Some(lead) = self.lead_of((*index, place), (bounds, &extent), view) {
            self.start_group_unless_last(lead, view);
            self.join_last_group(*index, view);
        }
    }

    fn bounds_of(&mut self, index: u32, view: &View<'_>) -> Option<Rect> {
        let known = &mut self.content(index).known_bounds;
        *known.get_or_insert_with(|| view.raster.bounds(index))
    }

    fn begin_frame(&mut self, changes: &Changes) {
        self.members.clear();
        self.groups.clear();
        let scrolls = self.scrolls.iter_mut().map(|(_, motion)| motion);
        (self.motions.iter_mut().chain(scrolls)).for_each(Motion::begin_frame);
        (self.contents.iter_mut()).for_each(|content| content.area_changed = 0.0);
        for (layer, rects) in changes.by_layer() {
            let area: f32 = rects.iter().map(|rect| rect.w * rect.h).sum();
            let content = self.content(layer);
            content.known_bounds = None;
            content.area_changed += area;
        }
    }

    // A layer that comes to rest in sight counts from the start of its track, so that it is drawn
    // together with what it moves along with.
    fn lead_of(
        &mut self,
        (index, place): (u32, &Placement),
        (bounds, extent): (Rect, &Extent),
        view: &View<'_>,
    ) -> Option<Lead> {
        let ahead = view.ahead(index);
        let end = ahead.map_or(*place, |[.., end]| end);
        let is_in_sight = [place, &end]
            .iter()
            .any(|place| view.has_in_sight(&view.shown(bounds, place)));
        let scroll = self.scroll_view_in_sight(index, view);
        let is_near = !view.reached(bounds, place).within(&view.near).is_empty();
        let leader = scroll.or_else(|| self.last_leader());
        let own = self.motion(index);
        let is_ahead = is_near && scroll.is_some();
        if !(is_in_sight || is_ahead || own.rode_with(leader)) {
            return None;
        }
        own.follow((place, ahead), extent, view);
        let own = &self.motions[index as usize];
        let rides =
            |leader: &Leader| own.rides_with(*leader, self.motion_of(*leader), scroll.is_some());
        let rides = leader.filter(rides);
        let leads = rides.is_none() && is_in_sight && own.moves && self.groups.len() < MOST_GROUPS;
        let over = self.last_leader_or_what_is_under();
        let own = self.motion(index);
        (own.rides, own.leads) = (rides, leads);
        match rides {
            Some(leader) => Some(Lead::Moving(leader)),
            None if leads => Some(Lead::Moving(Leader::Layer(index))),
            None => is_in_sight.then_some(Lead::Still { over }),
        }
    }

    fn scroll_view_in_sight(&mut self, index: u32, view: &View<'_>) -> Option<Leader> {
        let scroll_view = view.raster.scene().layer(index).scroll_view?;
        let base = scroll_view.base.index() as u32;
        let at = self.scrolls.iter().position(|(other, _)| *other == base);
        let at = at.unwrap_or_else(|| {
            self.scrolls.push((base, Motion::default()));
            self.scrolls.len() - 1
        });
        let place = view.raster.scene().layer(base).place;
        let clip = place.clip_rect()?;
        let motion = &mut self.scrolls[at].1;
        if !motion.is_seen {
            let extent = Extent::of_scroll_view(scroll_view, clip, &place);
            motion.follow((&place, view.ahead(base)), &extent, view);
        }
        let is_in_sight = view.has_in_sight(&pixels_of(clip, view.scale()));
        let leader = Leader::Scroll(base);
        let has_room = self.groups.len() < MOST_GROUPS || self.last_leader() == Some(leader);
        (is_in_sight && has_room).then_some(leader)
    }

    pub(crate) fn settle(&mut self) {
        let scrolls = self.scrolls.iter_mut().map(|(_, motion)| motion);
        (self.motions.iter_mut().chain(scrolls)).for_each(Motion::settle);
    }

    pub(crate) fn has_settled(&self) -> bool {
        !self.motions.iter().any(Motion::may_settle)
    }

    pub(crate) fn area_shown(&self, view: &View<'_>, member: &(u32, Placement)) -> Area {
        let (index, place) = member;
        let content = self.contents.get(*index as usize);
        let bounds = content.and_then(|content| content.known_bounds);
        let bounds = bounds.unwrap_or_else(|| view.raster.bounds(*index));
        bounds.map_or(Area::EMPTY, |bounds| view.shown(bounds, place))
    }

    fn last_leader(&self) -> Option<Leader> {
        match self.groups.last()?.lead {
            Lead::Moving(leader) => Some(leader),
            Lead::Still { .. } => None,
        }
    }

    fn last_leader_or_what_is_under(&self) -> Option<Leader> {
        match self.groups.last()?.lead {
            Lead::Moving(leader) => Some(leader),
            Lead::Still { over } => over,
        }
    }

    fn content(&mut self, index: u32) -> &mut Content {
        let at = index as usize;
        if at >= self.contents.len() {
            self.contents.resize_with(at + 1, Content::default);
        }
        &mut self.contents[at]
    }

    fn motion(&mut self, index: u32) -> &mut Motion {
        let at = index as usize;
        if at >= self.motions.len() {
            self.motions.resize_with(at + 1, Motion::default);
        }
        &mut self.motions[at]
    }

    fn motion_of(&self, leader: Leader) -> &Motion {
        match leader {
            Leader::Layer(index) => &self.motions[index as usize],
            Leader::Scroll(base) => {
                let scroll = self.scrolls.iter().find(|(other, _)| *other == base);
                &scroll.expect("a scroll view that was followed").1
            }
        }
    }

    fn start_group_unless_last(&mut self, lead: Lead, view: &View<'_>) {
        if self.groups.last().is_none_or(|last| last.lead != lead) {
            self.start_group(lead, view);
        }
    }

    fn start_group(&mut self, lead: Lead, view: &View<'_>) {
        let (window, order) = (&view.window, self.groups.len() as i32);
        let (place, scrolls, clip_of_leader) = match lead {
            Lead::Still { .. } => (GroupPlace::at_rest(order, window), [false; 2], None),
            Lead::Moving(leader) => {
                let motion = self.motion_of(leader);
                let place = &motion.place;
                let fit = (motion.space).fit(place, motion.bounds, view);
                let clip = place.clip_rect();
                let pixels = clip.map(|clip| pixels_of(clip, view.scale()));
                let clip_of_leader = clip
                    .zip(pixels.as_ref())
                    .map(|(rect, pixels)| ClipOfLeader {
                        rect,
                        in_group: fit.before(pixels),
                    });
                let seen = pixels.map_or(window.clone(), |clip| clip.within(window));
                let place = GroupPlace {
                    order,
                    position: fit.position,
                    scale: fit.scale,
                    crop: fit.before(&seen),
                    opacity: place.opacity,
                };
                (place, motion.scrolls, clip_of_leader)
            }
        };
        let end = self.members.len();
        self.groups.push(Span {
            lead,
            members: end..end,
            content: Area::EMPTY,
            place,
            scrolls,
            clip_of_leader,
        });
    }

    fn join_last_group(&mut self, index: u32, view: &View<'_>) {
        let leader = self.last_leader().map(|leader| self.motion_of(leader));
        let (lead, space) = leader.map_or_else(
            || (Placement::default(), Space::default()),
            |motion| (motion.place, motion.space),
        );
        let Some(group) = self.groups.last_mut() else {
            return;
        };
        let own = &self.motions[index as usize].place;
        let bounds = self.contents[index as usize].known_bounds;
        let mut place = space.place_beside(own, &lead, view.scale());
        let clip = own.clip.and_then(|clip| {
            let of_leader = group.clip_of_leader.as_ref();
            space.clip_beside(&clip, (&lead, of_leader), view.scale())
        });
        place.clip = clip;
        if let Some(bounds) = bounds.flatten() {
            group.content = group.content.around(&view.reached(bounds, &place));
        }
        self.members.push((index, place));
        group.members.end = self.members.len();
    }
}
