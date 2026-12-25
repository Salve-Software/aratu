//! How far the back gesture of Android has come. Its recent versions only tell when it starts and
//! ends: an app that hears it goes on getting the touches, and works out the rest from them.

// How far the gesture pulls down a keyboard that it is going to close, of its height.
const KEYBOARD_PEEK: f32 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackTarget {
    Screen,
    Keyboard,
}

#[derive(Clone, Copy, Debug, Default)]
struct Moved {
    progress: f32,
    by: f32,
}

#[derive(Debug)]
pub(crate) struct BackSwipe {
    pub(crate) target: BackTarget,
    width: f32,
    from: Option<[f32; 2]>,
    own: Moved,
    told_from: Option<f32>,
    told: Option<Moved>,
}

impl BackSwipe {
    pub(crate) fn new(target: BackTarget, width: f32, finger: Option<[f32; 2]>) -> Self {
        Self {
            target,
            width: width.max(1.0),
            from: finger,
            own: Moved::default(),
            told_from: None,
            told: None,
        }
    }

    pub(crate) fn finger_moved(&mut self, [x, y]: [f32; 2]) {
        if let Some([from, height]) = self.from {
            let inward = if from < self.width / 2.0 {
                x - from
            } else {
                from - x
            };
            self.own = Moved {
                progress: (inward / self.width).clamp(0.0, 1.0),
                by: y - height,
            };
        }
    }

    pub(crate) fn finger_left(&mut self) {
        self.from = None;
    }

    pub(crate) fn began_at(&mut self, y: f32) {
        self.told_from = Some(y);
    }

    pub(crate) fn told(&mut self, progress: f32, y: f32) {
        let by = y - *self.told_from.get_or_insert(y);
        let by = if by.is_finite() { by } else { 0.0 };
        self.told = Some(Moved { progress, by });
    }

    pub(crate) fn progress(&self) -> f32 {
        let told = self.told.unwrap_or_default();
        self.own.progress.max(told.progress)
    }

    pub(crate) fn by(&self) -> f32 {
        self.told.unwrap_or(self.own).by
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
            let mut swipe = BackSwipe::new(BackTarget::Screen, 1_000.0, Some([from, 700.0]));
            assert_eq!((swipe.progress(), swipe.by()), (0.0, 0.0));
            swipe.finger_moved([from + 250.0 * inward, 760.0]);
            assert_eq!((swipe.progress(), swipe.by()), (0.25, 60.0));
            swipe.finger_moved([from + 100.0 * inward, 640.0]);
            assert_eq!((swipe.progress(), swipe.by()), (0.1, -60.0), "and back");
            swipe.finger_moved([from - 15.0 * inward, 700.0]);
            assert_eq!((swipe.progress(), swipe.by()), (0.0, 0.0));
        }
    }

    #[test]
    fn a_system_that_tells_the_progress_takes_the_finger_away() {
        let mut swipe = BackSwipe::new(BackTarget::Screen, 1_000.0, Some([10.0, 300.0]));
        swipe.began_at(300.0);
        swipe.finger_moved([20.0, 310.0]);
        assert_eq!(swipe.by(), 10.0, "nothing was told yet");
        swipe.finger_left();
        for (progress, y) in [(0.2, 320.0), (0.6, 290.0), (0.4, 300.0)] {
            swipe.told(progress, y);
            swipe.finger_moved([900.0, 900.0]);
            assert_eq!((swipe.progress(), swipe.by()), (progress, y - 300.0));
        }
    }

    #[test]
    fn a_gesture_without_a_finger_goes_nowhere_down() {
        let mut swipe = BackSwipe::new(BackTarget::Screen, 1_000.0, None);
        swipe.began_at(f32::NAN);
        swipe.told(0.3, f32::NAN);
        assert_eq!((swipe.progress(), swipe.by()), (0.3, 0.0));
    }

    #[test]
    fn a_keyboard_peeks_down_before_it_goes() {
        let mut swipe = BackSwipe::new(BackTarget::Keyboard, 1_000.0, Some([0.0, 0.0]));
        assert_eq!(swipe.target, BackTarget::Keyboard);
        assert_eq!(swipe.keyboard_height(800), 800);
        swipe.finger_moved([200.0, 0.0]);
        let part_way = swipe.keyboard_height(800);
        assert!(part_way < 780 && part_way > 720, "{part_way}");
        swipe.finger_moved([1_000.0, 0.0]);
        assert_eq!(swipe.keyboard_height(800), 720);
    }
}
