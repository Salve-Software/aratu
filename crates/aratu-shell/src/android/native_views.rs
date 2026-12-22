//! Native views and their touches.

use aratu_android::input::{MotionAction, MotionEvent};
use aratu_android::{Finger, Touch, TouchOpening};
use aratu_scene::HitArea;

use super::Runner;
use crate::App;
use crate::native::NativeViewChange;
use crate::touch_region::{inner_pixels, outer_pixels};
use crate::view_placement::ViewPlacement;

pub(super) fn to_placements(
    placements: &[(u32, ViewPlacement)],
) -> Vec<aratu_android::NativeViewPlacement> {
    let convert = |(number, placement): &(u32, ViewPlacement)| aratu_android::NativeViewPlacement {
        number: *number,
        size: placement.size,
        source_crop: placement.source_crop,
        dest_frame: placement.dest_frame,
    };
    placements.iter().map(convert).collect()
}

impl<A: App> Runner<A> {
    pub(super) fn update_native_views(&mut self, views: Vec<NativeViewChange>) {
        let Some(bridge) = &self.bridge else { return };
        for (number, view) in views {
            match view {
                Some(view) => bridge.add_native_view(number, self.painter.add_view(number), view),
                None => {
                    self.painter.remove_view(number);
                    bridge.remove_native_view(number);
                }
            }
        }
    }

    pub(super) fn update_touch_region(&mut self, is_idle: bool) {
        let scale = self.scale();
        let areas = self.session.native_view_hit_areas();
        let (Some(areas), Some(bridge)) = (self.touch_region.update(areas, is_idle), &self.bridge)
        else {
            return;
        };
        let opening = |(_, area): &(u32, HitArea)| TouchOpening {
            rect: inner_pixels(area.rect, scale),
            excluded: area
                .excluded
                .iter()
                .map(|over| outer_pixels(*over, scale))
                .collect(),
        };
        let openings: Vec<_> = areas.iter().map(opening).collect();
        bridge.set_touch_openings(&openings);
    }

    pub(super) fn touch_native_view(&mut self, event: &MotionEvent) -> bool {
        let action = event.action();
        if action == MotionAction::Down {
            let (scale, finger) = (self.scale(), event.pointer_at_index(0));
            let at = [finger.x() / scale, finger.y() / scale];
            self.touched_view = self.session.native_view_at(at).map(|(number, _)| number);
        }
        let (Some(number), Some(bridge)) = (self.touched_view, &self.bridge) else {
            return false;
        };
        let fingers = event.pointers().map(|finger| Finger {
            id: finger.pointer_id(),
            at: [finger.x(), finger.y()],
            pressure: finger.pressure(),
            size: finger.size(),
        });
        let index = match action {
            MotionAction::PointerDown | MotionAction::PointerUp => event.pointer_index() << 8,
            _ => 0,
        };
        let touch = Touch {
            began: event.down_time(),
            now: event.event_time(),
            action: u32::from(action) as i32 | index as i32,
            fingers: fingers.collect(),
            device: event.device_id(),
            source: u32::from(event.source()) as i32,
        };
        bridge.touch_native_view(number, &touch);
        if matches!(action, MotionAction::Up | MotionAction::Cancel) {
            self.touched_view = None;
        }
        true
    }
}
