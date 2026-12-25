//! How an element that is changed by hand moves, fades and turns, and where that puts it before
//! anything is drawn.

use aratu_layout::Axis;
use aratu_scene::{Rect, Scene, Transform};

use crate::element::lists::ScrollSpec;
use crate::host::Host;
use crate::host::bindings::Pose;
use crate::host::coordinates::to_edge;
use crate::host::nodes::NodeRef;
use crate::host::panes::{BoxTransform, Pane};

#[derive(Clone, Copy)]
pub(crate) struct Stance {
    pub(crate) offset: [f32; 2],
    pub(crate) opacity: f32,
    pub(crate) turn: Option<BoxTransform>,
}

impl Default for Stance {
    fn default() -> Self {
        Self {
            offset: [0.0, 0.0],
            opacity: 1.0,
            turn: None,
        }
    }
}

impl Stance {
    fn change(&mut self, pose: Pose) {
        match pose {
            Pose::Offset(by) => self.offset = by,
            Pose::Opacity(opacity) => self.opacity = opacity,
            Pose::Scale(by) => self.turn.get_or_insert(BoxTransform::AT_REST).scale = by,
            Pose::Rotation(by) => self.turn.get_or_insert(BoxTransform::AT_REST).radians = by,
            Pose::Slide(by) => self.turn.get_or_insert(BoxTransform::AT_REST).slide = by,
            _ => {}
        }
    }
}

impl Host {
    // Returns whether it was, as one that has a pane and follows nothing.
    #[inline]
    pub(super) fn pose_at_once(&mut self, target: NodeRef, pose: Pose) -> bool {
        let node = target.node;
        let is_alone = |host: &Self| host.is_alive(target) && !host.drafts.follows(node);
        let own = self.panes.moved.get(node).filter(|_| is_alone(self));
        if let Some(own) = own {
            self.pose_in_pane(node, own, pose);
        }
        own.is_some()
    }

    pub(super) fn pose_by_hand(&mut self, node: usize, pose: Pose) {
        if self.drafts.is_waiting(node) {
            return self.drafts.pose(node, pose);
        }
        if let Some(own) = self.panes.moved.get(node) {
            return self.pose_in_pane(node, own, pose);
        }
        let is_new = !self.edits.stances.contains_key(&node);
        if is_new && pose.is_at_rest() {
            return;
        }
        self.edits.posed.extend(is_new.then(|| self.node_ref(node)));
        self.edits.stances.entry(node).or_default().change(pose);
    }

    #[inline]
    fn pose_in_pane(&mut self, node: usize, own: usize, pose: Pose) {
        if !matches!(pose, Pose::Opacity(_)) {
            self.moves_in_float(node);
        }
        let turns = matches!(pose, Pose::Scale(_) | Pose::Rotation(_) | Pose::Slide(_));
        if turns && !pose.is_at_rest() {
            let turn = &mut self.panes[own].transform_values;
            turn.get_or_insert(BoxTransform::AT_REST);
        }
        self.pose(own, pose);
    }

    pub(super) fn pose_late(&mut self, scene: &mut Scene, target: NodeRef) {
        let stance = self.edits.stances.remove(&target.node);
        let Some((node, stance)) = self.live(target).zip(stance) else {
            return;
        };
        self.make_room_in_float(scene, node);
        let own = self.give_pane(scene, node);
        self.moves_in_float(node);
        let pane = &mut self.panes[own];
        (pane.offset, pane.opacity) = (stance.offset, stance.opacity);
        pane.transform_values = stance.turn;
        self.pending.scroll = true;
        self.follow_in_pane(node, own);
    }

    fn stance(&self, node: usize) -> Stance {
        if self.drafts.is_waiting(node) {
            return self.drafts.stance(node);
        }
        let Some(own) = self.panes.moved.get(node) else {
            return self.edits.stances.get(&node).copied().unwrap_or_default();
        };
        let pane = &self.panes[own];
        let outer = self.panes[pane.parent].origin;
        let is_stuck = pane.stick.is_some();
        Stance {
            offset: if is_stuck {
                [pane.origin[0] - outer[0], pane.origin[1] - outer[1]]
            } else {
                pane.shift()
            },
            opacity: pane.opacity,
            turn: pane.transform_values,
        }
    }

    fn scrolled_now(&self, node: usize) -> Option<(Axis, f64)> {
        if self.drafts.is_waiting(node) {
            return self.drafts.scroll(node).map(ScrollSpec::start);
        }
        let own = self.panes.of_node.get(node);
        let own = own.filter(|own| self.panes[*own].node.is_some());
        if let Some(renewal) = self.edits.renewals.get(&node) {
            let spec = renewal.scroll()?;
            let goes_on = |pane: &Pane| {
                let is_moved = pane.way.scrolled > pane.way.travel.least;
                is_moved && pane.way.axis == spec.axis && !spec.only_clips
            };
            if !own.is_some_and(|own| goes_on(&self.panes[own])) {
                return Some(spec.start());
            }
        }
        let own = own?;
        let pane = &self.panes[own];
        let mut scrolled = pane.way.scrolled;
        if self.pending.layout && scrolled > pane.way.travel.least {
            scrolled = scrolled.min(self.travel_now(own, node).most);
        }
        Some((pane.way.axis, scrolled - pane.way.base + pane.overscroll()))
    }

    // Maps from the corner of an element to what its parent is measured from.
    fn place_in_parent(&self, node: usize) -> Transform {
        let edge = |by: f32| to_edge(f64::from(by), self.view.2, true);
        let [left, top, w, h] = self.nodes.tree.rect(node);
        let Stance { offset, turn, .. } = self.stance(node);
        let [wide, tall] = turn.map_or([0.0, 0.0], |turn| [turn.slide[0] * w, turn.slide[1] * h]);
        let (across, down) = (edge(offset[0] + wide), edge(offset[1] + tall));
        let lift = self.nodes.lifts[node];
        let translate = [left + lift[0] + across, top + lift[1] + down];
        let mut place = Transform {
            translate,
            ..Transform::IDENTITY
        };
        if let Some(turn) = turn {
            let center = [translate[0] + w / 2.0, translate[1] + h / 2.0];
            place = place.then(&Transform::around(center, turn.scale, turn.radians));
        }
        let parent = self.nodes.tree.parent(node);
        if let Some((axis, by)) = parent.and_then(|parent| self.scrolled_now(parent)) {
            let by = to_edge(by, self.view.2, true);
            match axis {
                Axis::Horizontal => place.translate[0] -= by,
                Axis::Vertical => place.translate[1] -= by,
            }
        }
        place
    }

    pub(super) fn frame_at_once(&mut self, target: NodeRef) -> Option<Rect> {
        let node = self.live(target).filter(|_| self.view.2 > 0.0)?;
        if !self.is_attached(node) {
            return None;
        }
        if self.pending.layout {
            self.settle_layout();
            self.pending.layout = true;
        }
        let outward = self.ancestors(Some(node));
        let to_window = outward.fold(Transform::IDENTITY, |to_window, at| {
            to_window.then(&self.place_in_parent(at))
        });
        let [_, _, w, h] = self.nodes.tree.rect(node);
        Some(to_window.bounds(Rect::new(0.0, 0.0, w, h)))
    }
}
