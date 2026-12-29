//! Drawings that follow signals. The host asks them how they go on, for the compositor to play them.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::Element;
use super::media::ImageSource;

// Only `alike_while` changes it, so the linker finds it false in an app without such a drawing, and leaves
// out all that is behind it.
static ARE_ANY: AtomicBool = AtomicBool::new(false);

// One that cannot be shapes for the compositor is not asked for them again.
pub(crate) struct LiveDrawing {
    pub(crate) source: Box<dyn Fn() -> ImageSource>,
    pub(crate) is_alike: Rc<dyn Fn() -> bool>,
    pub(crate) is_for_frames: Cell<bool>,
}

impl LiveDrawing {
    #[inline]
    pub(crate) fn are_any() -> bool {
        ARE_ANY.load(Ordering::Relaxed)
    }
}

impl Element {
    /// Tells whether the source would give the image that is shown if it were read now. While it would, the
    /// compositor may play what reads the same signals and only moves. Both are also asked for times ahead.
    #[doc(hidden)]
    pub fn alike_while(self, is_alike: impl Fn() -> bool + 'static) -> Self {
        ARE_ANY.store(true, Ordering::Relaxed);
        self.with_picture("alike_while", |picture| {
            picture.is_alike = Some(Rc::new(is_alike));
        })
    }
}
