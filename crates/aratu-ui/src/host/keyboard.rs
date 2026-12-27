//! The soft keyboard: what asks for it, and scroll elements that put it away as they are dragged.

use aratu_layout::Axis;
use aratu_shell::Pointer;

use super::gestures::drags::{DragTarget, SLOP, is_apart};
use super::{Host, read, with};
use crate::element::lists::KeyboardDismiss;

// UIKit asks as a recognizer of its own begins, a moment before the drag does.
const LIKELY_DRAG: f32 = SLOP / 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum KeyboardRequest {
    Show,
    Hide,
}

/// Hides the soft keyboard, and the field keeps the focus. A touch in it brings the keyboard back.
pub fn hide_keyboard() {
    with(|host| host.request_keyboard(KeyboardRequest::Hide));
}

/// Shows the soft keyboard again for the field that has the focus.
pub fn show_keyboard() {
    with(|host| host.request_keyboard(KeyboardRequest::Show));
}

impl Host {
    pub(super) fn request_keyboard(&mut self, request: KeyboardRequest) {
        self.fields.keyboard_request = self.editing_field().map(|_| request);
    }

    pub(super) fn take_keyboard_request(&mut self) -> Option<KeyboardRequest> {
        let request = self.fields.keyboard_request.take();
        request.filter(|_| self.editing_field().is_some())
    }

    pub(super) fn keyboard_dismiss(&self, pane: usize) -> KeyboardDismiss {
        let is_editing = self.editing_field().is_some();
        let dismiss = is_editing.then(|| self.panes[pane].keyboard_dismiss);
        dismiss.unwrap_or_default()
    }

    fn keyboard_reach(&self, pointer: Pointer, to: [f32; 2]) -> Option<f32> {
        let mut fingers = self.pointers.fingers.iter();
        let finger = fingers.find(|finger| finger.pointer == pointer)?;
        let drag = finger.drag.as_ref()?;
        let target = match drag.target {
            None if is_apart(drag.origin, to, LIKELY_DRAG) => self.free_drag_target(drag, to),
            decided => decided,
        };
        let Some(DragTarget::Pane(index)) = target else {
            return None;
        };
        let pane = &self.panes[index];
        let follows = self.keyboard_dismiss(index) == KeyboardDismiss::Interactive;
        if !follows || pane.way.axis != Axis::Vertical {
            return None;
        }
        let shown = self.to_window_rect(pane.parent, self.nodes.frames[pane.node?]);
        let keyboard_top = self.view.1 - self.fields.keyboard_height;
        Some((keyboard_top - shown.y - shown.h).max(0.0))
    }
}

// The last request stands where nothing takes them.
pub(crate) fn is_wanted() -> bool {
    read(|host| {
        let is_shown = host.fields.keyboard_request == Some(KeyboardRequest::Show);
        is_shown && host.editing_field().is_some()
    })
}

pub(crate) fn keyboard_reach(pointer: Pointer, to: [f32; 2]) -> Option<f32> {
    read(|host| host.keyboard_reach(pointer, to))
}
