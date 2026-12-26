//! The touches, the wheel and the keys that the window gets.

use std::time::Instant;

use crate::choreographer::instant;

pub use ndk::event::Keycode;

const ACTION_MASK: i32 = 0xff;
const FINGER_SHIFT: i32 = 8;
const DOWN: i32 = 0;
const UP: i32 = 1;
const MOVE: i32 = 2;
const CANCEL: i32 = 3;
const FINGER_DOWN: i32 = 5;
const FINGER_UP: i32 = 6;
const SOURCE_MOUSE: i32 = 0x2002;

/// What the user does with the fingers, a mouse or a keyboard.
#[derive(Clone, Debug, PartialEq)]
pub enum InputEvent {
    Touched(Touch),
    WheelTurned(Wheel),
    KeyPressed(KeyPress),
}

/// What happened in a touch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchAction {
    /// The finger at an index of the pointers went down.
    Down {
        finger: usize,
        is_first: bool,
    },
    Moved,
    /// The finger at an index of the pointers went up.
    Up {
        finger: usize,
        is_last: bool,
    },
    Cancelled,
}

impl TouchAction {
    pub(crate) fn of(action: i32) -> Option<Self> {
        let finger = (action >> FINGER_SHIFT) as usize;
        Some(match action & ACTION_MASK {
            code @ (DOWN | FINGER_DOWN) => Self::Down {
                finger,
                is_first: code == DOWN,
            },
            code @ (UP | FINGER_UP) => Self::Up {
                finger,
                is_last: code == UP,
            },
            MOVE => Self::Moved,
            CANCEL => Self::Cancelled,
            _ => return None,
        })
    }
}

/// Where a finger is, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchPointer {
    pub id: i32,
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    pub size: f32,
}

/// A `MotionEvent` of a finger or of a button of the mouse, in pixels of the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Touch {
    pub(crate) action: i32,
    pub(crate) device: i32,
    pub(crate) source: i32,
    pub(crate) down_time_millis: i64,
    pub(crate) time_nanos: i64,
    pub pointers: Vec<TouchPointer>,
    pub(crate) earlier_times: Vec<i64>,
    pub(crate) earlier_places: Vec<[f32; 2]>,
}

impl Touch {
    /// Returns what happened, or `None` for what an app does not care for.
    pub fn action(&self) -> Option<TouchAction> {
        TouchAction::of(self.action)
    }

    pub fn time(&self) -> Instant {
        instant(self.time_nanos)
    }

    pub fn is_mouse(&self) -> bool {
        self.source & SOURCE_MOUSE == SOURCE_MOUSE
    }

    /// Returns where a pointer was since the last touch, from the oldest place on.
    pub fn earlier(&self, pointer: usize) -> impl Iterator<Item = ([f32; 2], Instant)> {
        let places = self.earlier_places.iter().skip(pointer);
        let places = places.step_by(self.pointers.len().max(1));
        let times = self.earlier_times.iter().map(|time| instant(*time));
        places.copied().zip(times)
    }

    /// Returns the same touch, but cancelled.
    pub fn cancelled(&self) -> Self {
        Self {
            action: CANCEL,
            ..self.clone()
        }
    }
}

/// A turn of the wheel of a mouse, in pixels of the window and notches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    pub at: [f32; 2],
    pub turned: [f32; 2],
    pub time: Instant,
}

/// A key of a keyboard that went down, or that repeats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyPress {
    pub code: Keycode,
    pub character: Option<char>,
    pub has_shift: bool,
    pub has_alt: bool,
    pub has_control: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(action: i32, fingers: usize, earlier: &[i64]) -> Touch {
        let pointer = |id: usize| TouchPointer {
            id: id as i32,
            x: 100.0 * id as f32,
            y: 0.0,
            pressure: 1.0,
            size: 0.1,
        };
        let places = |time: &i64| {
            let y = *time as f32;
            (0..fingers).map(move |finger| [100.0 * finger as f32, y])
        };
        Touch {
            action,
            device: 0,
            source: 0x1002,
            down_time_millis: 0,
            time_nanos: 9,
            pointers: (0..fingers).map(pointer).collect(),
            earlier_times: earlier.to_vec(),
            earlier_places: earlier.iter().flat_map(places).collect(),
        }
    }

    #[test]
    fn each_finger_has_the_places_where_it_was_before() {
        let moved = touch(MOVE, 2, &[3, 6]);
        let earlier: Vec<_> = moved.earlier(1).collect();
        assert_eq!(
            earlier,
            [([100.0, 3.0], instant(3)), ([100.0, 6.0], instant(6))]
        );
        assert_eq!(touch(MOVE, 1, &[]).earlier(0).count(), 0);
    }

    #[test]
    fn a_finger_that_goes_down_is_told_by_its_index() {
        let down = |finger, is_first| Some(TouchAction::Down { finger, is_first });
        assert_eq!(touch(DOWN, 1, &[]).action(), down(0, true));
        assert_eq!(touch(1 << 8 | FINGER_DOWN, 2, &[]).action(), down(1, false));
    }

    #[test]
    fn what_hovers_is_no_touch() {
        const HOVER_MOVE: i32 = 7;
        assert_eq!(touch(HOVER_MOVE, 1, &[]).action(), None);
    }
}
