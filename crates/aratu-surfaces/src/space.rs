//! The pixels a group is drawn in, and how they go to the window. The compositor moves them, and
//! shows them larger or smaller, without anything being drawn again.

use aratu_raster::Area;
use aratu_scene::{Clip, Corners, Placement, Rect, Transform};

use crate::motion::{is_same_edge, is_whole, position};
use crate::view::View;

pub(crate) const UNSCALED: [f32; 2] = [1.0; 2];
const PIXEL_PARTS: f32 = 256.0;
const FAR: f32 = 1e6;

// It is where the leader of the group rests, or where its track ends, so that nothing is drawn again
// there. A leader on the way to another size is drawn for the larger one, from the corner of its
// content.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Space {
    matrix: [f32; 4],
    leader_at: [f32; 2],
    is_from_corner: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct ClipOfLeader {
    pub(crate) rect: Rect,
    pub(crate) in_group: Area,
}

pub(crate) struct Fit {
    pub(crate) position: [i32; 2],
    pub(crate) scale: [f32; 2],
}

impl Default for Space {
    fn default() -> Self {
        Self::around(&Placement::default(), 1.0)
    }
}

pub(crate) fn differs_in_size_only(one: &Placement, other: &Placement) -> bool {
    let is_upright = |place: &Placement| {
        let [across, slant, lean, down] = place.transform.matrix;
        slant == 0.0 && lean == 0.0 && across >= 0.0 && down >= 0.0
    };
    one.stretch == other.stretch && is_upright(one) && is_upright(other)
}

fn is_as_large(one: [f32; 4], other: [f32; 4]) -> bool {
    one[0] >= other[0] && one[3] >= other[3]
}

pub(crate) fn has_shrunk(from: &Placement, to: &Placement) -> bool {
    !is_as_large(to.transform.matrix, from.transform.matrix)
}

pub(crate) fn as_large_as_both(now: &Placement, end: &Placement) -> Placement {
    let mut larger = if has_shrunk(now, end) { *now } else { *end };
    let [one, other] = [now, end].map(|place| place.transform.matrix);
    larger.transform.matrix = std::array::from_fn(|at| one[at].max(other[at]));
    larger
}

pub(crate) fn growth_between(from: [f32; 4], to: [f32; 4]) -> [f32; 2] {
    if from == to {
        UNSCALED
    } else {
        [to[0] / from[0], to[3] / from[3]]
    }
}

impl Space {
    pub(crate) fn around(lead: &Placement, scale: f32) -> Self {
        Self {
            matrix: lead.transform.matrix,
            leader_at: position(lead).map(|side| side * scale),
            is_from_corner: false,
        }
    }

    pub(crate) fn with_room_around(lead: &Placement, enlarged: f32, view: &View<'_>) -> Self {
        let around = Self::around(lead, view.scale());
        let room = |side: u32| (side as f32 * (1.0 - 1.0 / enlarged) / 2.0).round();
        let [beside, above] = view.window.size().map(room);
        let [x, y] = around.leader_at.map(|side| side / enlarged);
        Self {
            matrix: around.matrix.map(|part| part / enlarged),
            leader_at: [x + beside, y + above],
            ..around
        }
    }

    fn from_corner(lead: &Placement, bounds: Rect, view: &View<'_>) -> Self {
        let around = Self::around(lead, view.scale());
        let corner = view.reached(bounds, lead).origin();
        Self {
            leader_at: [0, 1].map(|axis| around.leader_at[axis] - corner[axis] as f32),
            is_from_corner: true,
            ..around
        }
    }

    pub(crate) fn of_member(&self, there: &Placement, scale: f32) -> Self {
        Self {
            matrix: there.transform.matrix,
            leader_at: there.transform.translate.map(|side| side * scale),
            ..*self
        }
    }

    pub(crate) fn has_size_of(&self, lead: &Placement) -> bool {
        self.matrix == lead.transform.matrix
    }

    pub(crate) fn take_size_of(&mut self, lead: &Placement, scale: f32) {
        if !self.has_size_of(lead) {
            *self = Self::around(lead, scale);
        }
    }

    pub(crate) fn move_whole_pixels_from(&mut self, lead: &Placement, scale: f32) {
        let at = position(lead).map(|side| side * scale);
        let moved = [0, 1].map(|axis| (at[axis] - self.leader_at[axis]).round());
        self.leader_at = [at[0] - moved[0], at[1] - moved[1]];
    }

    pub(crate) fn has_room_for(&self, lead: &Placement) -> bool {
        is_as_large(self.matrix, lead.transform.matrix)
    }

    pub(crate) fn make_room_for(&mut self, lead: &Placement, bounds: Rect, view: &View<'_>) {
        if !self.is_from_corner || !self.has_room_for(lead) {
            *self = Self::from_corner(lead, bounds, view);
        }
    }

    pub(crate) fn growth(&self, lead: &Placement) -> [f32; 2] {
        growth_between(self.matrix, lead.transform.matrix)
    }

    pub(crate) fn fit(&self, lead: &Placement, bounds: Rect, view: &View<'_>) -> Fit {
        let at = position(lead).map(|side| side * view.scale());
        let (growth, from) = (self.growth(lead), self.leader_at);
        if growth == UNSCALED {
            return Fit {
                position: [0, 1].map(|axis| (at[axis] - from[axis]).round() as i32),
                scale: UNSCALED,
            };
        }
        let own = self.place_beside(lead, lead, view.scale());
        let Area { across, down } = view.reached(bounds, &own);
        let sides = [(0, across), (1, down)].map(|(axis, side)| {
            let (start, end) = (side.start as f32, side.end as f32);
            let shown = |edge: f32| (at[axis] + (edge - from[axis]) * growth[axis]).round();
            let length = (shown(end) - shown(start)).max(1.0);
            let scale = length / (end - start).max(1.0);
            ((shown(start) - start * scale).round() as i32, scale)
        });
        Fit {
            position: sides.map(|(position, _)| position),
            scale: sides.map(|(_, scale)| scale),
        }
    }

    pub(crate) fn place_beside(&self, own: &Placement, lead: &Placement, scale: f32) -> Placement {
        let (at, growth) = (position(own), self.growth(lead));
        let translate = [0, 1].map(|axis| self.edge_beside(at[axis], axis, (lead, growth), scale));
        let [a, b, c, d] = own.transform.matrix;
        let matrix = if own.transform.matrix == lead.transform.matrix {
            self.matrix
        } else {
            [a / growth[0], b / growth[1], c / growth[0], d / growth[1]]
        };
        let share = own.opacity / lead.opacity.max(f32::EPSILON);
        Placement {
            offset: [0.0, 0.0],
            stretch: own.stretch,
            transform: Transform { matrix, translate },
            opacity: if is_whole(share) { 1.0 } else { share },
            clip: None,
        }
    }

    // The group is cut along the clip of its leader, so an edge that comes from there is left out:
    // it stays in the window while the content of the group moves. One with a round corner is kept
    // where it is in the window now.
    pub(crate) fn clip_beside(
        &self,
        clip: &Clip,
        (lead, of_leader): (&Placement, Option<&ClipOfLeader>),
        scale: f32,
    ) -> Option<Clip> {
        let growth = self.growth(lead);
        let edges = |rect: Rect| [rect.x, rect.y, rect.x + rect.w, rect.y + rect.h];
        let (own, corners) = (edges(clip.rect), clip.corners());
        let of_leader = of_leader.map(|leader| {
            let Area { across, down } = &leader.in_group;
            let there = [across.start, down.start, across.end, down.end];
            (edges(leader.rect), there.map(|edge| edge as f32 / scale))
        });
        let sides = [Corners::LEFT, Corners::TOP, Corners::RIGHT, Corners::BOTTOM];
        let past = [-FAR, -FAR, FAR, FAR];
        let mut is_cut = false;
        let [left, top, right, bottom] = std::array::from_fn(|edge| {
            let leader = of_leader.filter(|(edges, _)| is_same_edge(edges[edge], own[edge]));
            let is_round = corners.bits() & sides[edge].bits() != 0;
            is_cut |= leader.is_none() || is_round;
            match leader {
                Some(_) if !is_round => past[edge],
                Some((_, there)) => there[edge],
                None => self.edge_beside(own[edge], edge % 2, (lead, growth), scale),
            }
        });
        let there = Rect::new(left, top, right - left, bottom - top);
        is_cut.then(|| clip.over(there, 1.0 / growth[0]))
    }

    fn edge_beside(
        &self,
        edge: f32,
        axis: usize,
        (lead, growth): (&Placement, [f32; 2]),
        scale: f32,
    ) -> f32 {
        let there = (edge - position(lead)[axis]) / growth[axis] + self.leader_at[axis] / scale;
        rounded(there, scale)
    }
}

fn rounded(side: f32, scale: f32) -> f32 {
    (side * scale * PIXEL_PARTS).round() / PIXEL_PARTS / scale
}

impl Fit {
    pub(crate) fn before(&self, Area { across, down }: &Area) -> Area {
        let before = |axis: usize, edge: i32| {
            let moved = edge - self.position[axis];
            if self.scale[axis] == 1.0 {
                moved
            } else {
                (moved as f32 / self.scale[axis]).round() as i32
            }
        };
        Area {
            across: before(0, across.start)..before(0, across.end),
            down: before(1, down.start)..before(1, down.end),
        }
    }
}
