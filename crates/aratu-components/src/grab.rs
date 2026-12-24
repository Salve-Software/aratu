//! What a finger takes hold of, which may be on its way.

use aratu_ui::{Signal, stop_animation};

// Returns where the signal was when the drag took it. Until then `start` is `None`.
pub(crate) fn grab(start: &mut Option<f32>, moving: Signal<f32>) -> f32 {
    *start.get_or_insert_with(|| {
        stop_animation(moving);
        moving.get_untracked()
    })
}
