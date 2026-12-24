//! How far the back gesture of Android has come. Its recent versions only tell when it starts and
//! ends: an app that hears it goes on getting the touches, and works out the rest from them.

// How far the gesture pulls down a keyboard that it is going to close, of its height.
const KEYBOARD_PEEK: f32 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackTarget {
    Screen,
    Keyboard,
}

#[derive(Debug)]
pub(crate) struct BackSwipe {
    pub(crate) target: BackTarget,
    width: f32,
    from: Option<f32>,
    own: f32,
    told: f32,
}

impl BackSwipe {
    pub(crate) fn new(target: BackTarget, width: f32, finger: Option<f32>) -> Self {
        Self {
            target,
            width: width.max(1.0),
            from: finger,
            own: 0.0,
            told: 0.0,
        }
    }

    pub(crate) fn finger_moved(&mut self, x: f32) {
        if let Some(from) = self.from {
            let inward = if from < self.width / 2.0 {
                x - from
            } else {
                from - x
            };
            self.own = (inward / self.width).clamp(0.0, 1.0);
        }
    }

    pub(crate) fn finger_left(&mut self) {
        self.from = None;
    }

    pub(crate) fn told(&mut self, progress: f32) {
        self.told = progress;
    }

    pub(crate) fn progress(&self) -> f32 {
        self.own.max(self.told)
    }

    pub(crate) fn keyboard_height(&self, whole: i32) -> i32 {
        let left = 1.0 - self.progress();
        let pulled = KEYBOARD_PEEK * (1.0 - left.powi(3));
        whole - (whole as f32 * pulled).round() as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finger_from_either_edge_brings_the_gesture_along() {
        for (from, inward) in [(20.0, 1.0), (980.0, -1.0)] {
            let mut swipe = BackSwipe::new(BackTarget::Screen, 1_000.0, Some(from));
            assert_eq!(swipe.progress(), 0.0);
            swipe.finger_moved(from + 250.0 * inward);
            assert_eq!(swipe.progress(), 0.25);
            swipe.finger_moved(from + 100.0 * inward);
            assert_eq!(swipe.progress(), 0.1, "and back");
            swipe.finger_moved(from - 15.0 * inward);
            assert_eq!(swipe.progress(), 0.0);
        }
    }

    #[test]
    fn a_system_that_tells_the_progress_takes_the_finger_away() {
        let mut swipe = BackSwipe::new(BackTarget::Screen, 1_000.0, Some(10.0));
        swipe.told(0.0);
        swipe.finger_moved(20.0);
        swipe.finger_left();
        for progress in [0.2, 0.6, 0.4] {
            swipe.told(progress);
            swipe.finger_moved(900.0);
            assert_eq!(swipe.progress(), progress);
        }
    }

    #[test]
    fn a_keyboard_peeks_down_before_it_goes() {
        let mut swipe = BackSwipe::new(BackTarget::Keyboard, 1_000.0, Some(0.0));
        assert_eq!(swipe.target, BackTarget::Keyboard);
        assert_eq!(swipe.keyboard_height(800), 800);
        swipe.finger_moved(200.0);
        let part_way = swipe.keyboard_height(800);
        assert!(part_way < 780 && part_way > 720, "{part_way}");
        swipe.finger_moved(1_000.0);
        assert_eq!(swipe.keyboard_height(800), 720);
    }
}
