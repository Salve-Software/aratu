//! The fingers of who uses the app.

use aratu_shell::{Access, Pointer};

use super::{FRAME_SECONDS, Headless};
use crate::animation;
use crate::host::way_to_show::line_of_cover;
use crate::host::{gestures, keyboard};

const HOLD_SECONDS: f64 = 0.6;
const LONGEST_WAIT_SECONDS: f64 = 2.0;
const STILL: f32 = 0.5;
const TOUCH: Pointer = Pointer::Touch(0);

impl Headless {
    fn wait_until_still(&mut self, label: &str) {
        let end = self.clock + LONGEST_WAIT_SECONDS;
        let mut place = self.middle_of(label);
        while animation::is_any_ending() && self.clock < end {
            self.advance(self.frame);
            let before = std::mem::replace(&mut place, self.middle_of(label));
            let moved = place
                .zip(before)
                .map(|([x, y], [was_x, was_y])| (x - was_x).hypot(y - was_y));
            if moved.is_none_or(|moved| moved < STILL) {
                return;
            }
        }
    }

    fn middle_of(&self, label: &str) -> Option<[f32; 2]> {
        let [x, y, width, height] = self.find(label)?.frame;
        Some([x + width / 2.0, y + height / 2.0])
    }

    #[track_caller]
    fn touchable(&mut self, label: &str) -> (u64, [f32; 2]) {
        self.wait_until_still(label);
        self.bring_in_sight(label);
        let Access { id, frame, .. } = self.found(label);
        let place = self.place_to_touch(label, frame);
        if let Some(line) = line_of_cover(&self.scene, id, place) {
            panic!(
                "{label:?} is under the element made at {line}, which takes the touch. \
                 `hit_test(HitTest::Nothing)` on that one lets it through, and `tap_at` touches \
                 whatever is there"
            );
        }
        (id, place)
    }

    /// Taps the element with this label. A finger scrolls to one that is out of sight before, and waits
    /// for one that still moves, as on a screen that comes in.
    #[track_caller]
    pub fn tap(&mut self, label: &str) {
        let (id, [x, y]) = self.touchable(label);
        if self.tapped.replace(id) != Some(id) {
            gestures::end_streak();
        }
        self.tap_at(x, y);
    }

    pub fn tap_at(&mut self, x: f32, y: f32) {
        gestures::finger_down(&mut self.scene, TOUCH, [x, y], self.clock);
        self.flush();
        self.advance(0.05);
        self.finger = [x, y];
        self.lift();
    }

    /// Long presses the element with this label.
    #[track_caller]
    pub fn hold(&mut self, label: &str) {
        let (_, place) = self.touchable(label);
        self.press(place);
        self.advance(HOLD_SECONDS);
        self.lift();
    }

    /// Drags a finger from one point to another in `seconds`, and lifts it.
    pub fn drag(&mut self, from: [f32; 2], to: [f32; 2], seconds: f32) {
        self.press(from);
        self.move_finger(to, seconds);
        self.lift();
    }

    /// Like `drag`, with the finger held where it goes down for as long as a long press takes.
    pub fn drag_held(&mut self, from: [f32; 2], to: [f32; 2], seconds: f32) {
        self.press(from);
        self.advance(HOLD_SECONDS);
        self.move_finger(to, seconds);
        self.lift();
    }

    /// Puts a finger down, which stays there until `lift`.
    pub fn press(&mut self, at: [f32; 2]) {
        self.finger = at;
        gestures::finger_down(&mut self.scene, TOUCH, at, self.clock);
        self.flush();
    }

    /// Moves the finger that is down to another point, in `seconds`.
    pub fn move_finger(&mut self, to: [f32; 2], seconds: f32) {
        let steps = (f64::from(seconds) / FRAME_SECONDS).ceil().max(2.0) as u32;
        let from = self.finger;
        for step in 1..=steps {
            self.advance(FRAME_SECONDS);
            let part = step as f32 / steps as f32;
            self.finger = [0, 1].map(|at| from[at] + (to[at] - from[at]) * part);
            gestures::finger_move(TOUCH, self.finger, self.clock);
            self.flush();
        }
    }

    /// Lifts the finger that is down.
    pub fn lift(&mut self) {
        let lifted = gestures::finger_up(&self.scene, TOUCH, self.finger, self.clock);
        if lifted.focuses_field {
            keyboard::show_keyboard();
        }
        self.flush();
    }

    /// Pinches with two fingers around a point: `apart` is their distance before and after, `turn`
    /// the rotation in radians.
    pub fn pinch(&mut self, about: [f32; 2], apart: [f32; 2], turn: f32, seconds: f32) {
        let steps = (f64::from(seconds) / FRAME_SECONDS).ceil().max(2.0) as u32;
        let at = |part: f32, side: f32| {
            let reach = side * (apart[0] + (apart[1] - apart[0]) * part) / 2.0;
            let (down, across) = (turn * part).sin_cos();
            [about[0] + reach * across, about[1] + reach * down]
        };
        let fingers = [(TOUCH, -1.0), (Pointer::Touch(1), 1.0)];
        for (finger, side) in fingers {
            gestures::finger_down(&mut self.scene, finger, at(0.0, side), self.clock);
        }
        for step in 1..=steps {
            self.advance(FRAME_SECONDS);
            for (finger, side) in fingers {
                gestures::finger_move(finger, at(step as f32 / steps as f32, side), self.clock);
            }
            self.flush();
        }
        for (finger, side) in fingers {
            gestures::finger_up(&self.scene, finger, at(1.0, side), self.clock);
        }
        self.flush();
    }
}

#[cfg(test)]
mod tests {
    use crate::{Headless, HitTest, Rgba, Signal, column, list, row, signal, text};

    fn covered(finds: HitTest) -> usize {
        let taps = signal(0);
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            let save = text("Save")
                .padding(20.0)
                .on_tap(move || taps.update(|taps| *taps += 1));
            let veil = row()
                .absolute()
                .inset(0.0)
                .background(Rgba::BLACK.with_opacity(0.2));
            column().fill().child(save).child(veil.hit_test(finds))
        });
        app.tap("Save");
        taps.get()
    }

    #[test]
    #[should_panic(
        expected = "\"Save\" is under the element made at crates/aratu-ui/src/headless/touch"
    )]
    fn a_tap_that_another_element_takes_is_told() {
        covered(HitTest::Boxes);
    }

    #[test]
    fn a_tap_goes_through_what_lets_it() {
        assert_eq!(covered(HitTest::Nothing), 1);
    }

    #[test]
    fn a_finger_scrolls_a_list_and_the_list_coasts() {
        let mut app = Headless::new(400.0, 800.0, 1.0, || {
            let row = |index: Signal<usize>| text(move || format!("Row {}", index.get()));
            list(1_000, 50.0, row).fill()
        });
        assert_eq!(app.read()[0], "Row 0");

        app.drag([200.0, 700.0], [200.0, 200.0], 0.1);
        app.settle();

        let first = &app.read()[0];
        let row: usize = first["Row ".len()..].parse().expect("a number");
        assert!(
            row > 15,
            "ten rows under the finger and more after it: {first}"
        );
    }
}
