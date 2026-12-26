//! Events from the Java side of the activity.

use aratu_android::{AccessAction as NativeAction, Event};
use aratu_scene::Rgba;

use super::Runner;
use super::back_swipe::back_edge;
use crate::access_ids::AccessIds;
use crate::back_swipe::BackTarget;
use crate::{AccessAction, App, BackPreview, EditState, Input, Key, Modifiers};

fn to_access_action(action: NativeAction) -> AccessAction {
    match action {
        NativeAction::Activate => AccessAction::Activate,
        NativeAction::ScrollBackward => AccessAction::ScrollBackward,
        NativeAction::ScrollForward => AccessAction::ScrollForward,
        NativeAction::Reveal => AccessAction::Reveal,
        NativeAction::SetText(text) => AccessAction::SetText(text),
        NativeAction::Increment => AccessAction::Adjust(true),
        NativeAction::Decrement => AccessAction::Adjust(false),
        NativeAction::Named(index) => AccessAction::Perform(index),
    }
}

impl<A: App> Runner<A> {
    pub(super) fn take_java_events(&mut self) {
        let events = match &self.bridge {
            Some(bridge) => bridge.take_events(),
            None => return,
        };
        for event in events {
            if let Some(input) = self.handle_event(event) {
                self.dispatch(input);
            }
        }
    }

    fn handle_event(&mut self, event: Event) -> Option<Input> {
        match event {
            Event::Input(event) => {
                self.handle_input(event);
                None
            }
            Event::InsetsChanged(insets, bottom_bar) => {
                self.insets = Some(insets);
                self.bottom_bar = Some(bottom_bar);
                self.keyboard = None;
                self.keyboard_drag = None;
                self.thrown_at = None;
                Some(Input::Resize)
            }
            Event::KeyboardMoving(motion) => {
                self.keyboard_moving(motion);
                None
            }
            Event::TextEdited(state) => {
                let state = EditState::from_utf16(state.text, state.selection, state.composing);
                self.mirror.heard(&state);
                Some(Input::Edit(state))
            }
            Event::TextSubmitted => Some(Input::Key {
                key: Key::Enter,
                modifiers: Modifiers {
                    command: true,
                    ..Modifiers::default()
                },
            }),
            Event::FocusLost => Some(Input::FocusLost),
            Event::MenuClosed => {
                self.mirror.menu_closed();
                Some(Input::MenuClosed)
            }
            Event::BackStarted { edge, y } => {
                self.start_back_swipe(BackTarget::Screen);
                if let Some(swipe) = &mut self.back_swipe {
                    swipe.began_at(y);
                }
                Some(Input::BackPreview(BackPreview::Began(back_edge(edge))))
            }
            Event::KeyboardBackStarted => {
                self.start_back_swipe(BackTarget::Keyboard);
                None
            }
            Event::BackProgressed { progress, y } => {
                if let Some(swipe) = &mut self.back_swipe {
                    swipe.told(progress, y);
                }
                self.show_back_progress();
                None
            }
            Event::KeyboardBackEnded => {
                self.back_swipe = None;
                None
            }
            Event::BackCancelled => {
                self.back_swipe = None;
                Some(Input::BackPreview(BackPreview::Cancelled))
            }
            Event::BackInvoked => {
                self.back_swipe = None;
                Some(Input::Back)
            }
            Event::MemoryLow => Some(Input::LowMemory),
            Event::LinkOpened(link) => {
                self.session.open_link(&link);
                self.request_frame();
                None
            }
            Event::AccessibilityChanged { enabled } => {
                self.is_reader_on = enabled;
                self.access_ids = AccessIds::default();
                self.session.resend_access();
                None
            }
            Event::AccessibilityAction { id, action } => {
                self.perform_access_action(id, to_access_action(action));
                None
            }
            Event::FocusRingChanged { id, color, width } => {
                let [alpha, red, green, blue] = color.to_be_bytes();
                let color = Rgba([red, green, blue, alpha]);
                let width = width as f32 / self.scale();
                self.perform_access_action(id, AccessAction::SetFocusRing { color, width });
                None
            }
            Event::NativeViewDrawn { serial } => {
                self.painter.view_drawn(serial);
                None
            }
            Event::TouchReturned(touch) => {
                self.take_returned_touch(touch);
                None
            }
        }
    }
}
