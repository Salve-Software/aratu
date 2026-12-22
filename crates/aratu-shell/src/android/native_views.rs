//! Native views and their touches.

use aratu_android::input::{MotionAction, MotionEvent, Pointer};
use aratu_android::{NativeViewPlacement, Touch, TouchOpening, TouchPointer};
use aratu_scene::HitArea;

use super::Runner;
use crate::App;
use crate::native::NativeViewChange;
use crate::touch_region::{inner_pixels, outer_pixels};
use crate::view_placement::ViewPlacement;

pub(super) fn to_native_placements(
    placements: &[(u32, ViewPlacement)],
) -> Vec<NativeViewPlacement> {
    let convert = |(number, placement): &(u32, ViewPlacement)| NativeViewPlacement {
        number: *number,
        size: placement.size,
        source_crop: placement.source_crop,
        dest_frame: placement.dest_frame,
    };
    placements.iter().map(convert).collect()
}

fn to_touch_opening(area: &HitArea, scale: f32) -> TouchOpening {
    let excluded = area.excluded.iter();
    TouchOpening {
        rect: inner_pixels(area.rect, scale),
        excluded: excluded.map(|rect| outer_pixels(*rect, scale)).collect(),
    }
}

fn to_touch(event: &MotionEvent) -> Touch {
    let action = event.action();
    let index = match action {
        MotionAction::PointerDown | MotionAction::PointerUp => event.pointer_index() << 8,
        _ => 0,
    };
    Touch {
        down_time: event.down_time(),
        event_time: event.event_time(),
        action: u32::from(action) as i32 | index as i32,
        pointers: event.pointers().map(to_touch_pointer).collect(),
        device: event.device_id(),
        source: u32::from(event.source()) as i32,
    }
}

fn to_touch_pointer(pointer: Pointer<'_>) -> TouchPointer {
    TouchPointer {
        id: pointer.pointer_id(),
        x: pointer.x(),
        y: pointer.y(),
        pressure: pointer.pressure(),
        size: pointer.size(),
    }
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
        let Some(bridge) = &self.bridge else { return };
        if let Some(areas) = self.touch_region.update(areas, is_idle) {
            let openings: Vec<TouchOpening> = areas
                .iter()
                .map(|(_, area)| to_touch_opening(area, scale))
                .collect();
            bridge.set_touch_openings(&openings);
        }
    }

    pub(super) fn touch_native_view(&mut self, event: &MotionEvent) -> bool {
        let action = event.action();
        if action == MotionAction::Down {
            let scale = self.scale();
            let pointer = event.pointer_at_index(0);
            let position = [pointer.x() / scale, pointer.y() / scale];
            let view = self.session.native_view_at(position);
            self.touched_view = view.map(|(number, _)| number);
        }
        let (Some(number), Some(bridge)) = (self.touched_view, &self.bridge) else {
            return false;
        };
        bridge.touch_native_view(number, &to_touch(event));
        if matches!(action, MotionAction::Up | MotionAction::Cancel) {
            self.touched_view = None;
        }
        true
    }
}
