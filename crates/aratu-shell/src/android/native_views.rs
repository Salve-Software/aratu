//! Native views and their touches.

use aratu_android::input::{self, MotionAction, MotionEvent};
use aratu_android::{
    NativeViewPlacement, NativeViewSurroundings, ReturnedTouch, Touch, TouchPhase, TouchPointer,
};
use aratu_scene::{HitArea, Rgba};

use super::Runner;
use crate::surroundings::{Surroundings, inner_pixels, outer_pixels};
use crate::view_placement::ViewPlacement;
use crate::{App, Pointer, TracePoint};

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

// Each window numbers its own fingers, and a native view is in another one.
const FIRST_RETURNED_FINGER: u32 = 1 << 16;
const DRAG_DIRECTIONS: [[f32; 2]; 4] = [[-1.0, 0.0], [1.0, 0.0], [0.0, -1.0], [0.0, 1.0]];

fn to_native_surroundings(around: &Surroundings, scale: f32) -> NativeViewSurroundings {
    let HitArea { rect, excluded } = &around.touch_area;
    let excluded = excluded.iter();
    NativeViewSurroundings {
        view: around.view,
        color_under: to_argb(around.color_under),
        app_drags: around.app_drags,
        touch_area: inner_pixels(*rect, scale),
        excluded: excluded.map(|rect| outer_pixels(*rect, scale)).collect(),
    }
}

fn to_argb(Rgba([red, green, blue, alpha]): Rgba) -> i32 {
    i32::from_be_bytes([alpha, red, green, blue])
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

fn to_touch_pointer(pointer: input::Pointer<'_>) -> TouchPointer {
    TouchPointer {
        id: pointer.pointer_id(),
        x: pointer.x(),
        y: pointer.y(),
        pressure: pointer.pressure(),
        size: pointer.size(),
    }
}

impl<A: App> Runner<A> {
    pub(super) fn update_native_views(&mut self) {
        let appearance = self.appearance();
        let Some(bridge) = &self.bridge else { return };
        for (number, view) in self.views_to_change.drain(..) {
            if let Some(view) = view {
                let color_under = to_argb(self.session.color_under(number, appearance));
                bridge.add_native_view(number, self.painter.add_view(number), view, color_under);
            } else {
                self.painter.remove_view(number);
                bridge.remove_native_view(number);
            }
        }
    }

    pub(super) fn update_surroundings(&mut self, is_idle: bool) {
        let scale = self.scale();
        let surroundings = self.surroundings_at_rest();
        let Some(bridge) = &self.bridge else { return };
        if let Some(changed) = self.surroundings.update(surroundings, is_idle) {
            let changed = changed.iter();
            let changed = changed.map(|around| to_native_surroundings(around, scale));
            bridge.set_native_view_surroundings(&changed.collect::<Vec<_>>());
        }
    }

    fn surroundings_at_rest(&mut self) -> Vec<Surroundings> {
        let areas = self.session.native_view_hit_areas();
        if areas.is_empty() {
            return Vec::new();
        }
        let appearance = self.appearance();
        let session = &mut self.session;
        let surroundings = areas.into_iter().map(|(view, touch_area)| Surroundings {
            view,
            color_under: session.color_under(view, appearance),
            app_drags: DRAG_DIRECTIONS.map(|travel| session.can_drag_around(view, travel)),
            touch_area,
        });
        surroundings.collect()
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

    pub(super) fn cancel_native_touch(&mut self, event: &MotionEvent) {
        if let (Some(number), Some(bridge)) = (self.touched_view.take(), &self.bridge) {
            let cancelled = Touch {
                action: u32::from(MotionAction::Cancel) as i32,
                ..to_touch(event)
            };
            bridge.touch_native_view(number, &cancelled);
        }
    }

    pub(super) fn take_returned_touch(&mut self, touch: ReturnedTouch) {
        let at = touch.at.map(|at| at / self.scale());
        let point = TracePoint {
            at,
            time: touch.time,
        };
        let pointer = Pointer::Touch(FIRST_RETURNED_FINGER + touch.finger);
        match touch.phase {
            TouchPhase::Down => self.finger_down(pointer, point),
            TouchPhase::Move => self.finger_moved(pointer, point),
            TouchPhase::Up => self.finger_up(pointer, point),
            TouchPhase::Cancel => self.touches_cancelled(touch.time),
        }
    }
}
