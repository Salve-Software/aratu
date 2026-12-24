//! Touches and keys.

use aratu_android::InputStatus;
use aratu_android::input::{
    Axis, InputEvent, KeyAction, KeyEvent, KeyMapChar, Keycode, MotionAction, MotionEvent, Source,
};

use super::Runner;
use crate::{App, Input, Key, Modifiers, Pointer, TracePoint};

const WHEEL_LINE: f32 = 40.0;

fn key_of(code: Keycode) -> Option<Key> {
    Some(match code {
        Keycode::Del => Key::Backspace,
        Keycode::ForwardDel => Key::Delete,
        Keycode::DpadLeft => Key::Left,
        Keycode::DpadRight => Key::Right,
        Keycode::DpadUp => Key::Up,
        Keycode::DpadDown => Key::Down,
        Keycode::MoveHome => Key::Home,
        Keycode::MoveEnd => Key::End,
        Keycode::Enter | Keycode::NumpadEnter => Key::Enter,
        Keycode::Escape => Key::Escape,
        Keycode::Tab => Key::Tab,
        _ => return None,
    })
}

impl<A: App> Runner<A> {
    fn go_back(&mut self) {
        match (&self.bridge, self.can_go_back) {
            (Some(bridge), false) => bridge.leave_app(),
            _ => self.dispatch(Input::Back),
        }
    }

    pub(super) fn take_input(&mut self) {
        if !std::mem::take(&mut self.input_available) {
            return;
        }
        let activity = self.activity.clone();
        let Ok(mut events) = activity.input_events_iter() else {
            return;
        };
        while events.next(|event| match event {
            InputEvent::MotionEvent(motion) => self.handle_motion(motion),
            InputEvent::KeyEvent(key) => self.handle_key(key),
            _ => InputStatus::Unhandled,
        }) {}
    }

    fn handle_motion(&mut self, event: &MotionEvent) -> InputStatus {
        match event.action() {
            MotionAction::Down | MotionAction::PointerDown => self.painter.raise_rate(),
            MotionAction::Move => self.painter.keep_rate_high(),
            _ => {}
        }
        if self.take_back_touch(event) {
            self.cancel_native_touch(event);
            return InputStatus::Handled;
        }
        if self.touch_native_view(event) {
            return InputStatus::Handled;
        }
        let scale = self.scale();
        let time = aratu_android::instant(event.event_time());
        let mouse = matches!(event.source(), Source::Mouse);
        let at = |index: usize| {
            let pointer = event.pointer_at_index(index);
            let which = if mouse {
                Pointer::Mouse
            } else {
                Pointer::Touch(pointer.pointer_id().unsigned_abs())
            };
            let at = [pointer.x() / scale, pointer.y() / scale];
            (which, TracePoint { at, time })
        };
        match event.action() {
            MotionAction::Down | MotionAction::PointerDown => {
                let (pointer, point) = at(event.pointer_index());
                self.finger_down(pointer, point);
            }
            MotionAction::Move => {
                for index in 0..event.pointer_count() {
                    let (pointer, point) = at(index);
                    for earlier in event.pointer_at_index(index).history() {
                        let place = [earlier.x() / scale, earlier.y() / scale];
                        let time = aratu_android::instant(earlier.event_time());
                        self.finger_moved(pointer, TracePoint { at: place, time });
                    }
                    self.finger_moved(pointer, point);
                }
            }
            MotionAction::Up | MotionAction::PointerUp => {
                let (pointer, point) = at(event.pointer_index());
                self.finger_up(pointer, point);
            }
            MotionAction::Cancel => self.touches_cancelled(time),
            MotionAction::Scroll => {
                let (_, TracePoint { at: [x, y], .. }) = at(0);
                let wheel = event.pointer_at_index(0);
                let scrolled = Input::Scroll {
                    x,
                    y,
                    dx: wheel.axis_value(Axis::Hscroll) * WHEEL_LINE,
                    dy: wheel.axis_value(Axis::Vscroll) * WHEEL_LINE,
                };
                self.dispatch_at(scrolled, time);
            }
            _ => return InputStatus::Unhandled,
        }
        InputStatus::Handled
    }

    fn handle_key(&mut self, event: &KeyEvent) -> InputStatus {
        let code = event.key_code();
        let state = event.meta_state();
        let modifiers = Modifiers {
            shift: state.shift_on(),
            alt: state.alt_on(),
            command: state.ctrl_on(),
        };
        let named = key_of(code);
        let typed = match named {
            Some(_) => None,
            None => self.typed_character(event),
        };
        if named.is_none() && typed.is_none() && code != Keycode::Back {
            return InputStatus::Unhandled;
        }
        if event.action() == KeyAction::Up {
            return InputStatus::Handled;
        }
        match (named, typed) {
            (Some(key), _) => self.dispatch(Input::Key { key, modifiers }),
            (None, Some(KeyMapChar::Unicode(typed))) => {
                let typed = self.combine_accent(event.device_id(), typed);
                self.handle_character(typed, modifiers);
            }
            (None, Some(KeyMapChar::CombiningAccent(accent))) => self.accent = Some(accent),
            _ => self.go_back(),
        }
        InputStatus::Handled
    }

    fn typed_character(&self, event: &KeyEvent) -> Option<KeyMapChar> {
        let keys = self.activity.device_key_character_map(event.device_id());
        let mut state = event.meta_state();
        if state.ctrl_on() {
            state.0 = 0;
        }
        match keys.ok()?.get(event.key_code(), state).ok()? {
            KeyMapChar::None => None,
            typed => Some(typed),
        }
    }

    fn combine_accent(&mut self, device: i32, letter: char) -> char {
        let accent = self.accent.take();
        let keys = self.activity.device_key_character_map(device).ok();
        accent
            .zip(keys)
            .and_then(|(accent, keys)| keys.get_dead_char(accent, letter).ok().flatten())
            .unwrap_or(letter)
    }

    fn handle_character(&mut self, typed: char, modifiers: Modifiers) {
        if modifiers.command {
            self.dispatch(Input::Key {
                key: Key::Character(typed),
                modifiers,
            });
        } else if !typed.is_control() {
            self.dispatch(Input::Text(typed.into()));
        }
    }
}
