//! Which layers go together in a group, and where each group goes.

use std::ops::Range;

use aratu_raster::Area;
use aratu_scene::{Placement, Rect, Transform};

use crate::changes::Changes;
use crate::compositor::GroupPlace;
use crate::motion::{Motion, is_same_edge, is_whole, position};
use crate::view::{View, pixels_of};

const MOST_GROUPS: usize = 100;
const PIXEL_PARTS: f32 = 64.0;
const FAR: f32 = 1e6;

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
        let layers = view.raster.layers();
        for (index, place) in layers.filter(|(_, place)| place.opacity > 0.0) {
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
        let (window, scale) = (&view.window, view.scale());
        let order = self.groups.len() as i32;
        let still = GroupPlace {
            order,
            position: [0, 0],
            crop: window.clone(),
            opacity: 1.0,
        };
        let (place, scrolls) = match lead {
            Lead::Still { .. } => (still, [false; 2]),
            Lead::Moving(leader) => {
                let motion = &self.motions[leader as usize];
                let place = &motion.place;
                let ([x, y], [from_x, from_y]) = (position(place), motion.drawn_at);
                let moved = |side: f32, from: f32| (side * scale - from).round() as i32;
                let position = [moved(x, from_x), moved(y, from_y)];
                let clip = place.clip.map(|clip| pixels_of(clip, scale));
                let seen = clip.map_or(window.clone(), |clip| clip.within(window));
                let place = GroupPlace {
                    order,
                    position,
                    crop: seen.moved(position.map(|side| -side)),
                    opacity: place.opacity,
                };
                (place, motion.scrolls)
            }
        };
        let end = self.members.len();
        self.groups.push(Span {
            lead,
            members: end..end,
            content: Area::EMPTY,
            place,
            scrolls,
        });
    }

    fn join_last_group(&mut self, index: u32, view: &View<'_>) {
        let Some(group) = self.groups.last_mut() else {
            return;
        };
        let Motion {
            place: own, bounds, ..
        } = &self.motions[index as usize];
        let (lead, drawn_at) = match group.lead {
            Lead::Still { .. } => (Placement::default(), [0.0; 2]),
            Lead::Moving(leader) => {
                let motion = &self.motions[leader as usize];
                (motion.place, motion.drawn_at)
            }
        };
        let place = place_beside(own, &lead, drawn_at, view.scale());
        if let Some(bounds) = bounds.flatten() {
            group.content = group.content.around(&view.reached(bounds, &place));
        }
        self.members.push((index, place));
        group.members.end = self.members.len();
    }
}

fn place_beside(own: &Placement, lead: &Placement, drawn_at: [f32; 2], scale: f32) -> Placement {
    let ([x, y], from) = (position(own), position(lead));
    let from = [0, 1].map(|axis| from[axis] - drawn_at[axis] / scale);
    let rounded = |side: f32| (side * scale * PIXEL_PARTS).round() / PIXEL_PARTS / scale;
    let share = own.opacity / lead.opacity.max(f32::EPSILON);
    Placement {
        offset: [0.0, 0.0],
        stretch: own.stretch,
        transform: Transform {
            matrix: own.transform.matrix,
            translate: [rounded(x - from[0]), rounded(y - from[1])],
        },
        opacity: if is_whole(share) { 1.0 } else { share },
        clip: (own.clip).and_then(|clip| clip_beside(clip, lead.clip, from, rounded)),
    }
}

// The group is cut along the clip of its leader, so an edge that comes from there is left out: it
// stays in the window while the content of the group moves.
fn clip_beside(
    clip: Rect,
    of_leader: Option<Rect>,
    [x, y]: [f32; 2],
    rounded: impl Fn(f32) -> f32,
) -> Option<Rect> {
    let edges = |clip: Rect| [clip.x, clip.y, clip.x + clip.w, clip.y + clip.h];
    let (own, of_leader) = (edges(clip), of_leader.map(edges));
    let is_of_leader =
        |edge: usize| of_leader.is_some_and(|edges| is_same_edge(edges[edge], own[edge]));
    let (from, past) = ([x, y, x, y], [-FAR, -FAR, FAR, FAR]);
    let [left, top, right, bottom] = std::array::from_fn(|edge| {
        if is_of_leader(edge) {
            past[edge]
        } else {
            rounded(own[edge] - from[edge])
        }
    });
    let is_cut = !(0..4).all(is_of_leader);
    is_cut.then(|| Rect::new(left, top, right - left, bottom - top))
}
