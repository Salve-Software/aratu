//! How an element that is changed by hand moves, fades and turns, and where that puts it before
//! anything is drawn.

use aratu_scene::{Rect, Scene, Transform};

use crate::element::lists::ScrollSpec;
use crate::host::Host;
use crate::host::bindings::Pose;
use crate::host::coordinates::to_edge;
use crate::host::nodes::NodeRef;
use crate::host::panes::BoxTransform;
use crate::host::way::{BOTH_AXES, Way};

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
        self.panes[own].is_only_to_float = false;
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
        self.place_again(own);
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
        let outer = self.panes[pane.parent].place.offset;
        let is_stuck = pane.stick.is_some();
        Stance {
            offset: if is_stuck {
                let [x, y] = pane.place.offset;
                self.turned_in(node, [x - outer[0], y - outer[1]])
            } else {
                pane.shift()
            },
            opacity: pane.opacity,
            turn: pane.transform_values,
        }
    }

    fn scrolled_now(&self, node: usize) -> Option<[f64; 2]> {
        if self.drafts.is_waiting(node) {
            return self.drafts.scroll(node).map(ScrollSpec::starts_at);
        }
        let spec = match self.edits.renewals.get(&node) {
            Some(renewal) => Some(renewal.scroll()?),
            None => None,
        };
        let own = self.panes.of_node.get(node);
        let own = own.filter(|own| self.panes[*own].node.is_some());
        let Some(own) = own else {
            return spec.map(ScrollSpec::starts_at);
        };
        let pane = &self.panes[own];
        let goes_on = |way: &&Way| {
            let is_moved = way.scrolled > way.travel.least;
            let goes_along =
                |spec: &ScrollSpec| spec.axis == pane.way.axis && spec.goes_along(way.axis);
            spec.is_none_or(|spec| is_moved && goes_along(spec))
        };
        let (shift, at_first) = (pane.shift_of_content(), spec.map(ScrollSpec::starts_at));
        Some(BOTH_AXES.map(|axis| {
            let way = pane.way_along(axis).filter(goes_on);
            way.map_or(at_first.unwrap_or_default()[axis as usize], |way| {
                let insets = spec.map_or(way.content_insets, |spec| spec.insets_along(axis));
                let scrolled = self.scrolled_after_layout(own, node, way, insets);
                shift[axis as usize] + scrolled - way.scrolled
            })
        }))
    }

    fn scrolled_after_layout(&self, pane: usize, node: usize, way: &Way, insets: [f32; 2]) -> f64 {
        let is_settled = !self.pending.layout && insets == way.content_insets;
        if is_settled || way.scrolled <= way.travel.least {
            return way.scrolled;
        }
        let travel = self.travel_with(pane, node, way, insets);
        travel.clamp(way.scrolled)
    }

    // Maps from the corner of an element to what its parent is measured from.
    fn place_in_parent(&self, node: usize) -> Transform {
        let edge = |by: f32| to_edge(f64::from(by), self.view.2, true);
        let [mut left, top, w, h] = self.nodes.tree.rect(node);
        let Stance { offset, turn, .. } = self.stance(node);
        let turn = turn.map(|turn| {
            if self.is_mirrored(node) {
                turn.mirrored()
            } else {
                turn
            }
        });
        let offset = self.turned_in(node, offset);
        let [wide, tall] = turn.map_or([0.0, 0.0], |turn| [turn.slide[0] * w, turn.slide[1] * h]);
        let (across, down) = (edge(offset[0] + wide), edge(offset[1] + tall));
        let lift = self.nodes.lifts[node];
        left += lift[0];
        let parent = self.nodes.tree.parent(node);
        if let Some(parent) = parent.filter(|parent| self.is_mirrored(*parent)) {
            let [.., room, _] = self.nodes.tree.rect(parent);
            left = room - left - w;
        }
        let translate = [left + across, top + lift[1] + down];
        let mut place = Transform {
            translate,
            ..Transform::IDENTITY
        };
        if let Some(turn) = turn {
            let center = [translate[0] + w / 2.0, translate[1] + h / 2.0];
            place = place.then(&Transform::around_axes(center, turn.scale, turn.radians));
        }
        let holder = parent.filter(|_| !self.masks.holds(node));
        let scrolled = holder.and_then(|parent| Some((parent, self.scrolled_now(parent)?)));
        if let Some((parent, shift)) = scrolled {
            let gone = shift.map(|by| to_edge(by, self.view.2, true));
            let [across, down] = self.turned_in(parent, gone);
            place.translate[0] -= across;
            place.translate[1] -= down;
        }
        place
    }

    fn laid_out_at_once(&mut self, target: NodeRef) -> Option<usize> {
        let node = self.live(target).filter(|_| self.view.2 > 0.0)?;
        if !self.is_attached(node) {
            return None;
        }
        if self.pending.layout {
            self.settle_layout();
            self.pending.layout = true;
        }
        Some(node)
    }

    pub(super) fn scrolls_at_once(&mut self, target: NodeRef) -> Option<[bool; 2]> {
        let node = self.laid_out_at_once(target)?;
        let index = self.scroller_of(target)?;
        let pane = &self.panes[index];
        let goes = |way: &Way| self.travel_with(index, node, way, way.content_insets);
        Some(BOTH_AXES.map(|axis| pane.way_along(axis).is_some_and(|way| goes(way).is_any())))
    }

    pub(super) fn frame_at_once(&mut self, target: NodeRef) -> Option<Rect> {
        let node = self.laid_out_at_once(target)?;
        let outward = self.ancestors(Some(node));
        let to_window = outward.fold(Transform::IDENTITY, |to_window, at| {
            to_window.then(&self.place_in_parent(at))
        });
        let [_, _, w, h] = self.nodes.tree.rect(node);
        let frame = to_window.bounds(Rect::new(0.0, 0.0, w, h));
        Some(self.frame_for_app(frame))
    }
}
