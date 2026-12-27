//! Native views and their touches.

use aratu_android::{
    NativeViewPlacement, NativeViewSurroundings, ReturnedTouch, Touch, TouchAction, TouchPhase,
};
use aratu_scene::{HitArea, Rgba};

use super::Runner;
use crate::native::NativeViewChange;
use crate::surroundings::{Surroundings, SurroundingsOfViews, inner_pixels, outer_pixels};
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

#[derive(Default)]
pub(super) struct NativeViews {
    pub(super) to_change: Vec<NativeViewChange>,
    pub(super) touched: Option<u32>,
    surroundings: SurroundingsOfViews,
}

impl<A: App> Runner<A> {
    pub(super) fn update_native_views(&mut self) {
        let (appearance, bridge) = (self.appearance(), &self.bridge);
        for (number, view) in self.native_views.to_change.drain(..) {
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
        if let Some(changed) = self.native_views.surroundings.update(surroundings, is_idle) {
            let changed = changed.iter();
            let changed = changed.map(|around| to_native_surroundings(around, scale));
            let changed: Vec<_> = changed.collect();
            self.bridge.set_native_view_surroundings(&changed);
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

    pub(super) fn touch_native_view(&mut self, touch: &Touch, action: TouchAction) -> bool {
        if let (TouchAction::Down { is_first: true, .. }, [finger, ..]) = (action, &*touch.pointers)
        {
            let position = [finger.x, finger.y].map(|at| at / self.scale());
            let view = self.session.native_view_at(position);
            self.native_views.touched = view.map(|(number, _)| number);
        }
        let Some(number) = self.native_views.touched else {
            return false;
        };
        self.bridge.touch_native_view(number, touch);
        if matches!(
            action,
            TouchAction::Up { is_last: true, .. } | TouchAction::Cancelled
        ) {
            self.native_views.touched = None;
        }
        true
    }

    pub(super) fn cancel_native_touch(&mut self, touch: &Touch) {
        if let Some(number) = self.native_views.touched.take() {
            self.bridge.touch_native_view(number, &touch.cancelled());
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
