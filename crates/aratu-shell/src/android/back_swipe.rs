//! The touches of the system's back gesture.

use aratu_android::input::{MotionAction, MotionEvent};

use super::Runner;
use super::keyboard::MovingKeyboard;
use crate::back_swipe::{BackSwipe, BackTarget};
use crate::{App, BackPreview, Input};

impl<A: App> Runner<A> {
    pub(super) fn start_back_swipe(&mut self, target: BackTarget) {
        let width = self.window.as_ref().map_or(0, |window| window.size()[0]);
        self.back_swipe = Some(BackSwipe::new(target, width as f32, self.finger_x));
        if self.touched_view.is_none() && self.finger_x.is_some() {
            self.dispatch(Input::Cancel);
        }
    }

    pub(super) fn show_back_progress(&mut self) {
        let Some(swipe) = &self.back_swipe else {
            return;
        };
        match (swipe.target, &self.keyboard) {
            (BackTarget::Screen, _) => {
                let progress = BackPreview::Moved(swipe.progress());
                self.dispatch(Input::BackPreview(progress));
            }
            (BackTarget::Keyboard, Some(MovingKeyboard::Held(held))) => {
                self.set_held_height(swipe.keyboard_height(held.whole));
            }
            _ => {}
        }
    }

    // Returns whether the touch is of the back gesture, and not for the app.
    pub(super) fn take_back_touch(&mut self, event: &MotionEvent) -> bool {
        let x = event.pointer_at_index(0).x();
        match event.action() {
            MotionAction::Down => {
                self.back_swipe = None;
                self.finger_x = Some(x);
            }
            MotionAction::Move => self.finger_x = Some(x),
            MotionAction::Up | MotionAction::Cancel => self.finger_x = None,
            _ => {}
        }
        let Some(swipe) = &mut self.back_swipe else {
            return false;
        };
        match event.action() {
            MotionAction::Move => {
                swipe.finger_moved(x);
                self.show_back_progress();
            }
            MotionAction::Up | MotionAction::Cancel => swipe.finger_left(),
            _ => {}
        }
        true
    }
}
