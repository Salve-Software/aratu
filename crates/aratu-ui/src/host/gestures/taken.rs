//! Whether a drag is for something in the app, or for what another app has around it.

use aratu_layout::Axis;
use aratu_scene::Scene;

use super::Finger;
use super::drags::DragTarget;
use crate::host::Host;

fn is_held(finger: &Finger) -> bool {
    let is_dragging = matches!(finger.drag_target(), Some(DragTarget::Pan(_)));
    finger.holder.is_some() || finger.selects || is_dragging
}

impl Host {
    // One that is dragged further than its end leaves the drag to what is around the app.
    fn can_scroll_on(&self, pane: usize, travel: [f32; 2]) -> bool {
        let [across, down] = self.travel_in(pane, travel);
        let axis = Axis::dominant(across, down);
        let way = self.turned_along(pane, axis, axis.component(across, down));
        let is_pulled = way > 0.0 && self.panes[pane].pull.is_some();
        is_pulled || self.can_follow(pane, axis, way) || self.takers_around(pane).is_some()
    }

    pub(crate) fn takes_drag(&self, scene: &Scene, [x, y]: [f32; 2], travel: [f32; 2]) -> bool {
        if self.is_pinching() || self.pointers.fingers.iter().any(|finger| is_held(finger)) {
            return true;
        }
        let hit = self.node_at(scene, x, y);
        match self.target_of_travel(hit, self.pane_around(hit), travel) {
            Some(DragTarget::Pan(_)) => true,
            Some(DragTarget::Pane(pane)) => self.can_scroll_on(pane, travel),
            None => false,
        }
    }
}
