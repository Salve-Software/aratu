//! The touches of the system's back gesture.

use aratu_android::input::{MotionAction, MotionEvent};

use super::Runner;
use super::keyboard::MovingKeyboard;
use crate::back_swipe::{BackSwipe, BackTarget};
use crate::{App, BackEdge, BackPreview, Input};

const EDGE_LEFT: i32 = 0;
const EDGE_RIGHT: i32 = 1;

pub(super) fn back_edge(of_event: i32) -> Option<BackEdge> {
    match of_event {
        EDGE_LEFT => Some(BackEdge::Left),
        EDGE_RIGHT => Some(BackEdge::Right),
        _ => None,
    }
}

impl<A: App> Runner<A> {
    pub(super) fn start_back_swipe(&mut self, target: BackTarget) {
        let width = self.window.as_ref().map_or(0, |window| window.size()[0]);
        self.back_swipe = Some(BackSwipe::new(target, width as f32, self.finger));
        if self.touched_view.is_none() && self.finger.is_some() {
            self.dispatch(Input::Cancel);
        }
    }

    pub(super) fn show_back_progress(&mut self) {
        let Some(swipe) = &self.back_swipe else {
            return;
        };
        match (swipe.target, &self.keyboard) {
            (BackTarget::Screen, _) => {
                let moved = BackPreview::Moved {
                    progress: swipe.progress(),
                    by: swipe.by() / self.scale(),
                };
                self.dispatch(Input::BackPreview(moved));
            }
            (BackTarget::Keyboard, Some(MovingKeyboard::Held(held))) => {
                self.set_held_height(swipe.keyboard_height(held.whole));
            }
            _ => {}
        }
    }

    // Returns whether the touch is of the back gesture, and not for the app.
    pub(super) fn take_back_touch(&mut self, event: &MotionEvent) -> bool {
        let finger = event.pointer_at_index(0);
        let finger = [finger.x(), finger.y()];
        match event.action() {
            MotionAction::Down => {
                self.back_swipe = None;
                self.finger = Some(finger);
            }
            MotionAction::Move => self.finger = Some(finger),
            MotionAction::Up | MotionAction::Cancel => self.finger = None,
            _ => {}
        }
        let Some(swipe) = &mut self.back_swipe else {
            return false;
        };
        match event.action() {
            MotionAction::Move => {
                swipe.finger_moved(finger);
                self.show_back_progress();
            }
            MotionAction::Up | MotionAction::Cancel => swipe.finger_left(),
            _ => {}
        }
        true
    }
}
