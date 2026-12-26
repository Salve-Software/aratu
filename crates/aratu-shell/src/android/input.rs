//! Touches and keys.

use aratu_android::{InputEvent, KeyPress, Keycode, Touch, TouchAction, TouchPointer, Wheel};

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
    pub(super) fn handle_input(&mut self, event: InputEvent) {
        match event {
            InputEvent::Touched(touch) => self.handle_touch(&touch),
            InputEvent::WheelTurned(wheel) => self.handle_wheel(wheel),
            InputEvent::KeyPressed(press) => self.handle_key(press),
        }
    }

    fn handle_touch(&mut self, touch: &Touch) {
        let Some(action) = touch.action() else { return };
        match action {
            TouchAction::Down { .. } => self.painter.touched(),
            TouchAction::Moved => self.painter.keep_rate_high(),
            _ => {}
        }
        if self.take_back_touch(touch, action) {
            return self.cancel_native_touch(touch);
        }
        if self.touch_native_view(touch, action) {
            return;
        }
        let (scale, time) = (self.scale(), touch.time());
        let is_mouse = touch.is_mouse();
        let which = |pointer: &TouchPointer| {
            if is_mouse {
                Pointer::Mouse
            } else {
                Pointer::Touch(pointer.id.unsigned_abs())
            }
        };
        let point = |[x, y]: [f32; 2], time| TracePoint {
            at: [x / scale, y / scale],
            time,
        };
        match action {
            TouchAction::Down { finger, .. } => {
                if let Some(pointer) = touch.pointers.get(finger) {
                    self.finger_down(which(pointer), point([pointer.x, pointer.y], time));
                }
            }
            TouchAction::Up { finger, .. } => {
                if let Some(pointer) = touch.pointers.get(finger) {
                    self.finger_up(which(pointer), point([pointer.x, pointer.y], time));
                }
            }
            TouchAction::Moved => {
                for (index, pointer) in touch.pointers.iter().enumerate() {
                    for (at, time) in touch.earlier(index) {
                        self.finger_moved(which(pointer), point(at, time));
                    }
                    self.finger_moved(which(pointer), point([pointer.x, pointer.y], time));
                }
            }
            TouchAction::Cancelled => self.touches_cancelled(time),
        }
    }

    fn handle_wheel(&mut self, wheel: Wheel) {
        let [x, y] = wheel.at.map(|at| at / self.scale());
        let [dx, dy] = wheel.turned.map(|notches| notches * WHEEL_LINE);
        self.dispatch_at(Input::Scroll { x, y, dx, dy }, wheel.time);
    }

    fn handle_key(&mut self, press: KeyPress) {
        let modifiers = Modifiers {
            shift: press.has_shift,
            alt: press.has_alt,
            command: press.has_control,
        };
        match (key_of(press.code), press.character) {
            (Some(key), _) => self.dispatch(Input::Key { key, modifiers }),
            (None, Some(typed)) if modifiers.command => self.dispatch(Input::Key {
                key: Key::Character(typed),
                modifiers,
            }),
            (None, Some(typed)) if !typed.is_control() => self.dispatch(Input::Text(typed.into())),
            _ => {}
        }
    }
}
