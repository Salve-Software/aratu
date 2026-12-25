//! Which layers go together in a group, and where each group goes.

use std::ops::Range;

use aratu_raster::Area;
use aratu_scene::Placement;

use crate::changes::Changes;
use crate::compositor::GroupPlace;
use crate::motion::Motion;
use crate::space::{ClipOfLeader, Space};
use crate::view::{View, pixels_of};

const MOST_GROUPS: usize = 100;

// Layers that stay are told apart by the group that moves under them, if there is one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lead {
    Still { over: Option<u32> },
    Moving(u32),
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

#[derive(Default)]
pub(crate) struct Arrangement {
    motions: Vec<Motion>,
    pub(crate) members: Vec<(u32, Placement)>,
    pub(crate) groups: Vec<Span>,
}

impl Arrangement {
    pub(crate) fn update(&mut self, view: &View<'_>, changes: &Changes) {
        self.members.clear();
        self.groups.clear();
        self.motions.iter_mut().for_each(Motion::begin_frame);
        for (layer, rects) in changes.by_layer() {
            let area = rects.iter().map(|rect| rect.w * rect.h).sum();
            self.motion(layer).content_changed(area);
        }
        self.start_group(Lead::Still { over: None }, view);
        let shows = |place: &Placement| place.opacity > 0.0 && place.transform.scale() > 0.0;
        for (index, place) in view.raster.layers().filter(|(_, place)| shows(place)) {
            let leader = self.last_leader();
            if self.motion(index).is_seen(view, (index, &place), leader) {
                let lead = self.lead_of(index);
                if self.groups.last().is_none_or(|last| last.lead != lead) {
                    self.start_group(lead, view);
                }
                self.join_last_group(index, view);
            }
        }
    }

    pub(crate) fn settle(&mut self) {
        self.motions.iter_mut().for_each(Motion::settle);
    }

    pub(crate) fn has_settled(&self) -> bool {
        !self.motions.iter().any(Motion::may_settle)
    }

    pub(crate) fn area_shown(&self, view: &View<'_>, member: &(u32, Placement)) -> Area {
        let (index, place) = member;
        let motion = self.motions.get(*index as usize);
        let bounds = motion.and_then(|motion| motion.bounds);
        let bounds = bounds.unwrap_or_else(|| view.raster.bounds(*index));
        bounds.map_or(Area::EMPTY, |bounds| view.shown(bounds, place))
    }

    fn last_leader(&self) -> Option<u32> {
        match self.groups.last()?.lead {
            Lead::Moving(leader) => Some(leader),
            Lead::Still { .. } => None,
        }
    }

    fn motion(&mut self, index: u32) -> &mut Motion {
        let at = index as usize;
        if at >= self.motions.len() {
            self.motions.resize_with(at + 1, Motion::default);
        }
        &mut self.motions[at]
    }

    fn lead_of(&mut self, index: u32) -> Lead {
        let own = &self.motions[index as usize];
        let (moves, last) = (own.moves, self.groups.last().map(|group| group.lead));
        let over = match last {
            Some(Lead::Moving(leader)) => {
                if own.rides_with(leader, &self.motions[leader as usize]) {
                    self.motion(index).rides = Some(leader);
                    return Lead::Moving(leader);
                }
                Some(leader)
            }
            Some(Lead::Still { over }) => over,
            None => None,
        };
        let leads = moves && self.groups.len() < MOST_GROUPS;
        let own = self.motion(index);
        (own.rides, own.leads) = (None, leads);
        if leads {
            Lead::Moving(index)
        } else {
            Lead::Still { over }
        }
    }

    fn start_group(&mut self, lead: Lead, view: &View<'_>) {
        let (window, order) = (&view.window, self.groups.len() as i32);
        let (place, scrolls, clip_of_leader) = match lead {
            Lead::Still { .. } => (GroupPlace::at_rest(order, window), [false; 2], None),
            Lead::Moving(leader) => {
                let motion = &self.motions[leader as usize];
                let place = &motion.place;
                let fit = (motion.space).fit(place, motion.bounds.flatten(), view);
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
        let Some(group) = self.groups.last_mut() else {
            return;
        };
        let Motion {
            place: own, bounds, ..
        } = &self.motions[index as usize];
        let (lead, space) = match group.lead {
            Lead::Still { .. } => (Placement::default(), Space::default()),
            Lead::Moving(leader) => {
                let motion = &self.motions[leader as usize];
                (motion.place, motion.space)
            }
        };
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
