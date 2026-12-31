//! Events from the Java side of the activity.

use aratu_android::{AccessAction as NativeAction, Event};
use aratu_scene::Rgba;

use super::Runner;
use super::access::ScreenReader;
use crate::{AccessAction, App, EditState, Input, Key, Modifiers};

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
    pub(super) fn take_events(&mut self) {
        let mut events = std::mem::take(&mut self.events);
        self.bridge.take_events(&mut events);
        for event in events.drain(..) {
            if let Some(input) = self.handle_event(event) {
                self.dispatch(input);
            }
        }
        self.events = events;
    }

    fn handle_event(&mut self, event: Event) -> Option<Input> {
        match event {
            Event::Activity(event) => {
                self.handle_activity_event(event);
                None
            }
            Event::Window(event) => {
                self.handle_window_event(event);
                None
            }
            Event::ConfigurationChanged => {
                self.configure();
                None
            }
            Event::Input(event) => {
                self.handle_input(event);
                None
            }
            Event::InsetsChanged(insets, bottom_bar) => {
                self.place.insets = Some(insets);
                self.place.bottom_bar = Some(bottom_bar);
                self.keyboard.has_arrived();
                Some(Input::Resize)
            }
            Event::KeyboardMoving(motion) => {
                self.keyboard_moving(motion);
                None
            }
            Event::TextEdited(state) => {
                let number = state.number;
                let state = EditState::from_utf16(state.text, state.selection, state.composing);
                if self.overwritten.had_seen_all(number) {
                    self.mirror.heard(&state);
                    return Some(Input::Edit(state));
                }
                let state = self.overwritten.join(number, state, self.mirror.state()?);
                state.map(Input::Edit)
            }
            Event::FieldFilled { number, text } => Some(Input::Fill {
                field: number,
                text,
            }),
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
            Event::Back(event) => self.handle_back_event(event),
            Event::MemoryLow => Some(Input::LowMemory),
            Event::LinkOpened(link) => {
                self.session.open_link(&link);
                self.request_frame();
                None
            }
            Event::AccessibilityChanged { enabled } => {
                self.reader = ScreenReader::turned(enabled);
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
            Event::NativeFieldShown { view, sides } => {
                let scale = self.scale();
                let [left, top, right, bottom] = sides.map(|side| side as f32 / scale);
                let frame = [left, top, right - left, bottom - top];
                Some(Input::NativeField { view, frame })
            }
            Event::TouchReturned(touch) => {
                self.take_returned_touch(touch);
                None
            }
        }
    }
}
