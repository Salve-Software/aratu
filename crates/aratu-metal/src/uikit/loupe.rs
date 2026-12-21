//! The system's loupe over the text a finger is on, which would hide it otherwise.

use std::cell::RefCell;

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};

use super::VIEW;

thread_local! {
    static SESSION: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
}

/// Shows the loupe over a caret of the view, or takes it there; on the main thread.
pub fn show_loupe(caret: [f32; 4]) {
    let [x, y, width, height] = caret.map(CGFloat::from);
    let caret = CGRect {
        origin: CGPoint { x, y },
        size: CGSize { width, height },
    };
    let middle = CGPoint {
        x: x + width / 2.0,
        y: y + height / 2.0,
    };
    let Some(session) = SESSION.with_borrow(Clone::clone).or_else(|| begin(middle)) else {
        return;
    };
    // SAFETY: `UITextLoupeSession` moves to a point and a caret in the view it began in.
    let _: () = unsafe {
        msg_send![&*session, moveToPoint: middle, withCaretRect: caret, trackingCaret: true]
    };
    SESSION.set(Some(session));
}

pub fn hide_loupe() {
    if let Some(session) = SESSION.take() {
        // SAFETY: `UITextLoupeSession` has `invalidate`, which takes nothing.
        let _: () = unsafe { msg_send![&*session, invalidate] };
    }
}

/// A loupe that comes out of a point of the view; systems before iOS 17 have none for such a view.
fn begin(at: CGPoint) -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"UITextLoupeSession")?;
    let view = VIEW.with_borrow(Clone::clone)?;
    // SAFETY: the class has this constructor, which takes a point, a view the loupe comes out of
    // or nil, and the view it looks at, and returns a session or nil.
    unsafe {
        msg_send![
            class,
            beginLoupeSessionAtPoint: at,
            fromSelectionWidgetView: Option::<&AnyObject>::None,
            inView: &*view
        ]
    }
}
