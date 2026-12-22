//! Native views and their touches.

use aratu_android::input::{MotionAction, MotionEvent};
use aratu_android::{Finger, Opening, Touch};
use aratu_scene::HitArea;

use super::Runner;
use crate::App;
use crate::native::NativeViewChange;
use crate::touch_region::{inner_pixels, outer_pixels};
use crate::view_placement::ViewPlacement;

pub(super) fn to_placements(seats: &[(u32, ViewPlacement)]) -> Vec<aratu_android::Seat> {
    let seat = |(number, seat): &(u32, ViewPlacement)| aratu_android::Seat {
        number: *number,
        size: seat.size,
        part: seat.part,
        place: seat.place,
    };
    seats.iter().map(seat).collect()
}

impl<A: App> Runner<A> {
    pub(super) fn update_native_views(&mut self, views: Vec<NativeViewChange>) {
        let Some(bridge) = &self.bridge else { return };
        for (number, view) in views {
            match view {
                Some(view) => bridge.bring_guest(number, self.painter.add_view(number), view),
                None => {
                    self.painter.remove_view(number);
                    bridge.leave_guest(number);
                }
            }
        }
    }

    pub(super) fn update_touch_region(&mut self, still: bool) {
        let scale = self.scale();
        let reaches = self.session.guest_reaches();
        let (Some(told), Some(bridge)) = (self.touch_region.update(reaches, still), &self.bridge)
        else {
            return;
        };
        let opening = |(_, reach): &(u32, HitArea)| Opening {
            sides: inner_pixels(reach.rect, scale),
            excluded: reach
                .excluded
                .iter()
                .map(|over| outer_pixels(*over, scale))
                .collect(),
        };
        let openings: Vec<_> = told.iter().map(opening).collect();
        bridge.open_guests(&openings);
    }

    pub(super) fn touch_native_view(&mut self, event: &MotionEvent) -> bool {
        let action = event.action();
        if action == MotionAction::Down {
            let (scale, finger) = (self.scale(), event.pointer_at_index(0));
            let at = [finger.x() / scale, finger.y() / scale];
            self.touched_view = self.session.guest_at(at).map(|(number, _)| number);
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
        bridge.touch_guest(number, &touch);
        if matches!(action, MotionAction::Up | MotionAction::Cancel) {
            self.touched_view = None;
        }
        true
    }
}
