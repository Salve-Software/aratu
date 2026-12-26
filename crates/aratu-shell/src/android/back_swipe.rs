//! The touches of the system's back gesture.

use aratu_android::{BackEvent, Touch, TouchAction};

use super::Runner;
use super::keyboard::MovingKeyboard;
use crate::back_swipe::{BackSwipe, BackTarget};
use crate::{App, BackEdge, BackPreview, Input};

const EDGE_LEFT: i32 = 0;
const EDGE_RIGHT: i32 = 1;

fn back_edge(of_event: i32) -> Option<BackEdge> {
    match of_event {
        EDGE_LEFT => Some(BackEdge::Left),
        EDGE_RIGHT => Some(BackEdge::Right),
        _ => None,
    }
}

impl<A: App> Runner<A> {
    pub(super) fn handle_back_event(&mut self, event: BackEvent) -> Option<Input> {
        match event {
            BackEvent::Started { edge, y } => {
                self.start_back_swipe(BackTarget::Screen);
                if let Some(swipe) = &mut self.back_swipe {
                    swipe.began_at(y);
                }
                Some(Input::BackPreview(BackPreview::Began(back_edge(edge))))
            }
            BackEvent::Progressed { progress, y } => {
                if let Some(swipe) = &mut self.back_swipe {
                    swipe.told(progress, y);
                }
                self.show_back_progress();
                None
            }
            BackEvent::Cancelled => {
                self.back_swipe = None;
                Some(Input::BackPreview(BackPreview::Cancelled))
            }
            BackEvent::Invoked => {
                self.back_swipe = None;
                Some(Input::Back)
            }
            BackEvent::KeyboardStarted => {
                self.start_back_swipe(BackTarget::Keyboard);
                None
            }
            BackEvent::KeyboardEnded => {
                self.back_swipe = None;
                None
            }
        }
    }

    fn start_back_swipe(&mut self, target: BackTarget) {
        let width = self.window.as_ref().map_or(0, |window| window.size()[0]);
        self.back_swipe = Some(BackSwipe::new(target, width as f32, self.finger));
        if self.touched_view.is_none() && self.finger.is_some() {
            self.dispatch(Input::Cancel);
        }
    }

    fn show_back_progress(&mut self) {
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
    pub(super) fn take_back_touch(&mut self, touch: &Touch, action: TouchAction) -> bool {
        let finger = touch.pointers.first().map(|finger| [finger.x, finger.y]);
        let has_ended = match action {
            TouchAction::Up { is_last, .. } => is_last,
            TouchAction::Cancelled => true,
            _ => false,
        };
        if matches!(action, TouchAction::Down { is_first: true, .. }) {
            self.back_swipe = None;
        }
        self.finger = finger.filter(|_| !has_ended);
        let Some(swipe) = &mut self.back_swipe else {
            return false;
        };
        if has_ended {
            swipe.finger_left();
        } else if let (TouchAction::Moved, Some(finger)) = (action, finger) {
            swipe.finger_moved(finger);
            self.show_back_progress();
        }
        true
    }
}
