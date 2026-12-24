//! A finger that scrolls content into the soft keyboard takes it along.

use std::time::Instant;

use super::Runner;
use crate::keyboard_drag::KeyboardDrag;
use crate::{App, Input, Pointer};

const SLOW_POINTS_PER_SECOND: f32 = 50.0;

impl<A: App> Runner<A> {
    pub(super) fn dispatch_touch(&mut self, input: Input, time: Instant) {
        match input {
            Input::Move { x, y, pointer } => {
                self.dispatch_at(input, time);
                self.drag_keyboard(pointer, [x, y], time);
            }
            Input::Up { pointer, .. } => {
                self.dispatch_at(input, time);
                self.throw_keyboard(pointer, time);
            }
            Input::Cancel => {
                self.dispatch_at(input, time);
                self.put_keyboard_back();
            }
            _ => self.dispatch_at(input, time),
        }
    }

    fn drag_keyboard(&mut self, pointer: Pointer, at: [f32; 2], time: Instant) {
        let holder = self.keyboard_drag.as_ref().map(|drag| drag.pointer);
        let may_drag = match holder {
            Some(holder) => holder == pointer,
            None => self.is_keyboard_up(),
        };
        if !may_drag {
            return;
        }
        let Some(reach) = self.session.keyboard_reach(pointer, at) else {
            return self.put_keyboard_back();
        };
        let y = at[1] * self.scale();
        if holder.is_none() {
            self.hold_keyboard(pointer, reach, y);
        }
        if let Some(drag) = &mut self.keyboard_drag {
            drag.follow(y, time);
            let height = drag.height();
            self.set_held_height(height);
        }
    }

    fn is_keyboard_up(&self) -> bool {
        let covered = self.insets.map_or(0, |[_, _, _, bottom]| bottom);
        self.keyboard.is_none() && covered > self.bottom_bar.unwrap_or(covered)
    }

    fn hold_keyboard(&mut self, pointer: Pointer, reach: f32, y: f32) {
        let (Some(bridge), Some(window), Some(insets)) = (&self.bridge, &self.window, self.insets)
        else {
            return;
        };
        let [_, height] = window.size();
        let whole = insets[3];
        let top = (height as i32 - whole) as f32 - reach * self.scale();
        self.keyboard_drag = Some(KeyboardDrag::new(pointer, whole, top.max(y)));
        bridge.hold_keyboard();
    }

    fn throw_keyboard(&mut self, pointer: Pointer, time: Instant) {
        let drag = self.keyboard_drag.take_if(|drag| drag.pointer == pointer);
        let Some(drag) = drag else { return };
        let release = drag.release(time, SLOW_POINTS_PER_SECOND * self.scale());
        self.thrown_at = Some(release.speed);
        if let Some(bridge) = &self.bridge {
            bridge.release_keyboard(release.is_shown);
        }
        if !release.is_shown {
            self.dispatch(Input::FocusLost);
        }
    }

    fn put_keyboard_back(&mut self) {
        if self.keyboard_drag.take().is_some()
            && let Some(bridge) = &self.bridge
        {
            bridge.release_keyboard(true);
        }
    }
}
