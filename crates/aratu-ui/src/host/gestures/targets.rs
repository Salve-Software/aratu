//! What a pointer that is down can still become: a tap, a long press or a text selection.

use aratu_scene::Scene;

use super::Host;
use crate::host::gestures::drags::is_past_slop;
use crate::host::gestures::handlers::GestureHandlers;
use crate::host::links::LinkRef;
use crate::host::nodes::NodeRef;

const LONG_PRESS_SECONDS: f64 = 0.5;
const LATE_SECONDS: f64 = 0.03;
const WAIT_FOR_LIFT_SECONDS: f64 = 0.05;
const REPEAT_TAP_SECONDS: f64 = 0.4;

/// Where an element was tapped, relative to its center, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TapPosition {
    pub about: [f32; 2],
    pub size: [f32; 2],
}

#[derive(Default)]
pub(crate) struct PressTargets {
    pub(crate) tap: Option<NodeRef>,
    pub(crate) double_tap: Option<NodeRef>,
    pub(crate) press: Option<NodeRef>,
    pub(crate) left: Option<NodeRef>,
    pub(crate) long_press: Option<(NodeRef, f64)>,
    pub(crate) text: Option<(NodeRef, f64)>,
    pub(crate) link: Option<LinkRef>,
    pub(crate) start: [f32; 2],
    pub(crate) touch: bool,
    pub(crate) has_waited: bool,
}

impl PressTargets {
    fn dues(&mut self) -> impl Iterator<Item = &mut f64> {
        let aimed = [&mut self.long_press, &mut self.text].into_iter();
        aimed.flatten().map(|(_, due)| due)
    }

    // The app may have been busy since the finger went down, which does not hold it.
    pub(crate) fn hold_from(&mut self, heard: f64) {
        for due in self.dues() {
            *due = due.max(heard + LONG_PRESS_SECONDS);
        }
    }

    // One that came due while the app was busy waits once for the lift that may be on its way.
    #[cold]
    pub(crate) fn waits_for_lift(&mut self, now: f64) -> bool {
        let is_late = self.dues().any(|due| now - *due > LATE_SECONDS);
        let waits = is_late && !std::mem::replace(&mut self.has_waited, true);
        if waits {
            let least = now + WAIT_FOR_LIFT_SECONDS;
            self.dues().for_each(|due| *due = due.max(least));
        }
        waits
    }

    pub(crate) fn is_past_slop(&self, to: [f32; 2]) -> bool {
        is_past_slop(self.start, to)
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct PressStreak {
    at: f64,
    place: [f32; 2],
    pub(crate) count: u32,
    tapped: Option<NodeRef>,
}

impl Host {
    pub(super) fn count_of_press(&self, at: [f32; 2], now: f64) -> u32 {
        let last = self.pointers.last_presses.get();
        let is_soon = last.count > 0 && now - last.at <= REPEAT_TAP_SECONDS;
        if is_soon && !is_past_slop(last.place, at) {
            last.count + 1
        } else {
            1
        }
    }

    pub(crate) fn press_field_at(
        &mut self,
        scene: &Scene,
        [x, y]: [f32; 2],
        touch: bool,
        now: f64,
    ) -> bool {
        let last = self.pointers.last_presses.get();
        let count = self.count_of_press([x, y], now);
        self.pointers.last_presses.set(PressStreak {
            at: now,
            place: [x, y],
            count,
            tapped: last.tapped.filter(|_| count > 1),
        });
        let hit = self.kept.hooks.and_then(|_| self.node_at(scene, x, y));
        let tapped = hit.and_then(|hit| self.link_at(hit, [x, y]));
        if tapped.is_some_and(LinkRef::is_box) {
            return false;
        }
        if self.press_field(scene, [x, y], count, touch) {
            return true;
        }
        let tapped = self.node_at(scene, x, y);
        if tapped.is_none_or(|node| self.handler_node(node, &self.handlers.taps).is_none()) {
            self.leave_field();
        }
        false
    }

    fn is_pressed_elsewhere(&self, target: NodeRef) -> bool {
        let mut fingers = self.pointers.fingers.iter();
        fingers.any(|finger| [finger.aim.tap, finger.aim.press].contains(&Some(target)))
    }

    pub(crate) fn press_targets(
        &self,
        scene: &Scene,
        hit: usize,
        at: [f32; 2],
        touch: bool,
        now: f64,
    ) -> PressTargets {
        if self.takes_no_fingers(hit) {
            return PressTargets {
                start: at,
                touch,
                ..PressTargets::default()
            };
        }
        let is_held = |node: &usize| {
            let GestureHandlers {
                long_presses,
                held_pans,
                ..
            } = &self.handlers;
            long_presses.contains_key(node) || held_pans.contains_key(node)
        };
        let held = self.ancestors(Some(hit)).find(is_held);
        let held = held.map(|node| self.node_ref(node));
        let text = self.field_at(scene, at[0], at[1]);
        let link = self.link_at(hit, at);
        let free = |target: &NodeRef| link.is_none() && !self.is_pressed_elsewhere(*target);
        PressTargets {
            tap: self.handler_node(hit, &self.handlers.taps).filter(free),
            double_tap: self.handler_node(hit, &self.handlers.double_taps),
            press: self.handler_node(hit, &self.handlers.presses).filter(free),
            left: None,
            long_press: held.map(|target| (target, now + LONG_PRESS_SECONDS)),
            text: text
                .filter(|_| touch && held.is_none())
                .map(|field| (self.node_ref(field), now + LONG_PRESS_SECONDS)),
            link,
            start: at,
            touch,
            has_waited: false,
        }
    }

    pub(crate) fn took_first_tap(&self, target: NodeRef, is_again: bool) -> bool {
        let mut streak = self.pointers.last_presses.get();
        if !is_again {
            streak.tapped = Some(target);
            self.pointers.last_presses.set(streak);
        }
        streak.tapped.is_none_or(|first| first == target)
    }

    pub(crate) fn center_of(&self, target: NodeRef) -> Option<TapPosition> {
        let frame = self.nodes.frames.get(target.node)?;
        Some(TapPosition {
            about: [0.0, 0.0],
            size: [frame.w, frame.h],
        })
    }

    pub(crate) fn tap_position(&self, target: NodeRef, at: [f32; 2]) -> Option<TapPosition> {
        let node = target.node;
        let [x, y] = self.to_content(self.containing_pane(node), at)?;
        let frame = self.nodes.frames[node];
        let about = [x - frame.x - frame.w / 2.0, y - frame.y - frame.h / 2.0];
        Some(TapPosition {
            about: self.turned_in(node, about),
            size: [frame.w, frame.h],
        })
    }

    pub(crate) fn is_over(&self, target: NodeRef, at: [f32; 2]) -> bool {
        let position = self.tap_position(target, at);
        position.is_some_and(|TapPosition { about, size }| {
            (0..2).all(|side| about[side].abs() <= size[side] / 2.0)
        })
    }
}
