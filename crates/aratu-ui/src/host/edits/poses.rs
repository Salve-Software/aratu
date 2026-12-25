//! How an element that is changed by hand moves, fades and turns, and where that puts it before
//! anything is drawn.

use aratu_layout::Axis;
use aratu_scene::{Rect, Scene, Transform};

use crate::host::Host;
use crate::host::bindings::Pose;
use crate::host::coordinates::to_edge;
use crate::host::nodes::NodeRef;
use crate::host::panes::BoxTransform;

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
    pub(super) fn pose_by_hand(&mut self, target: NodeRef, pose: Pose) {
        let Some(node) = self.live(target) else {
            return;
        };
        if self.drafts.is_waiting(node) {
            return self.drafts.pose(node, pose);
        }
        if let Some(own) = self.panes.moved[node] {
            if !matches!(pose, Pose::Opacity(_)) {
                self.moves_in_float(node);
            }
            let turns = matches!(pose, Pose::Scale(_) | Pose::Rotation(_) | Pose::Slide(_));
            if turns && !pose.is_at_rest() {
                let turn = &mut self.panes[own].transform_values;
                turn.get_or_insert(BoxTransform::AT_REST);
            }
            return self.pose(own, pose);
        }
        let is_new = !self.edits.stances.contains_key(&node);
        if is_new && pose.is_at_rest() {
            return;
        }
        self.edits.posed.extend(is_new.then_some(target));
        self.edits.stances.entry(node).or_default().change(pose);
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
    }

    fn stance(&self, node: usize) -> Stance {
        if self.drafts.is_waiting(node) {
            return self.drafts.stance(node);
        }
        let Some(own) = self.panes.moved[node] else {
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

    fn scrolled_now(&self, pane: usize, node: usize) -> [f32; 2] {
        let Self { panes, view, .. } = self;
        let axis = panes[pane].axis;
        let mut scrolled = panes[pane].scrolled;
        if self.pending.layout && scrolled > 0.0 && !panes[pane].only_clips {
            scrolled = scrolled.min(self.extent_now(pane, node));
        }
        let by = scrolled - panes[pane].base + panes[pane].overscroll();
        let by = to_edge(by, view.2, true);
        match axis {
            Axis::Horizontal => [by, 0.0],
            Axis::Vertical => [0.0, by],
        }
    }

    // Maps from the corner of an element to what its parent is measured from.
    fn place_in_parent(&self, node: usize) -> Transform {
        let edge = |by: f32| to_edge(f64::from(by), self.view.2, true);
        let [left, top, w, h] = self.nodes.tree.rect(node);
        let Stance { offset, turn, .. } = self.stance(node);
        let [wide, tall] = turn.map_or([0.0, 0.0], |turn| [turn.slide[0] * w, turn.slide[1] * h]);
        let (across, down) = (edge(offset[0] + wide), edge(offset[1] + tall));
        let translate = [left + across, top + self.nodes.lifts[node] + down];
        let mut place = Transform {
            translate,
            ..Transform::IDENTITY
        };
        if let Some(turn) = turn {
            let center = [translate[0] + w / 2.0, translate[1] + h / 2.0];
            place = place.then(&Transform::around(center, turn.scale, turn.radians));
        }
        let parent = self.nodes.tree.parent(node);
        let around = parent.and_then(|parent| Some((self.panes.of_node[parent]?, parent)));
        if let Some((pane, parent)) = around.filter(|(pane, _)| self.panes[*pane].node.is_some()) {
            let [across, down] = self.scrolled_now(pane, parent);
            place.translate[0] -= across;
            place.translate[1] -= down;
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
