//! What a finger that draws needs: each of its points, frames that show one refresh sooner, and when
//! they do.

use std::time::Instant;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{DefinedClass, msg_send};
use objc2_core_foundation::CGPoint;
use objc2_foundation::NSArray;

use super::VIEW;
use super::view::AratuView;
use crate::clock::instant;

pub(super) fn points_of(
    touch: &AnyObject,
    event: &AnyObject,
    view: &AratuView,
) -> Vec<([f32; 2], Instant)> {
    // SAFETY: `UIEvent` has this method, which returns an array of `UITouch` or nil.
    let coalesced: Option<Retained<NSArray<AnyObject>>> =
        unsafe { msg_send![event, coalescedTouchesForTouch: touch] };
    let place = |touch: &AnyObject| {
        // SAFETY: `UITouch` has both, and `preciseLocationInView:` takes a view.
        let (at, time): (CGPoint, f64) = unsafe {
            (
                msg_send![touch, preciseLocationInView: view],
                msg_send![touch, timestamp],
            )
        };
        ([at.x, at.y].map(|side| side as f32), instant(time))
    };
    coalesced.map_or_else(
        || vec![place(touch)],
        |touches| touches.iter().map(|touch| place(&touch)).collect(),
    )
}

/// Returns when what is drawn in this update of the view will be seen, from iOS 18 on.
pub fn next_presentation() -> Option<Instant> {
    let view = VIEW.with_borrow(Clone::clone)?;
    let class = AnyClass::get(c"UIUpdateInfo")?;
    // SAFETY: the class has the method since it came, and this is the main thread.
    let info: Option<Retained<AnyObject>> =
        unsafe { msg_send![class, currentUpdateInfoForView: &*view] };
    // SAFETY: `UIUpdateInfo` has this property, in seconds as Core Animation counts them.
    let seen: f64 = unsafe { msg_send![&*info?, estimatedPresentationTime] };
    (seen > 0.0).then(|| instant(seen))
}

/// Sets whether each frame shows one refresh sooner, from iOS 18 on. It has to draw little.
pub fn set_shows_sooner(is_on: bool) {
    let Some(view) = VIEW.with_borrow(Clone::clone) else {
        return;
    };
    let mut link = view.ivars().update_link.borrow_mut();
    if link.is_none()
        && let Some(class) = AnyClass::get(c"UIUpdateLink")
    {
        // SAFETY: the class has both methods since it came, and this is the main thread.
        *link = unsafe {
            let made: Option<Retained<AnyObject>> = msg_send![class, updateLinkForView: &*view];
            if let Some(made) = &made {
                let _: () = msg_send![&**made, setWantsImmediatePresentation: true];
            }
            made
        };
    }
    if let Some(link) = &*link {
        // SAFETY: as above.
        unsafe { msg_send![&**link, setEnabled: is_on] }
    }
}
