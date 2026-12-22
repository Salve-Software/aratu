//! Follows the keyboard, for what is over it to go with it.

use objc2::DefinedClass;
use objc2_quartz_core::CAMediaTiming;
use std::cell::RefCell;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send, sel};
use objc2_core_foundation::{CGFloat, CGRect};
use objc2_foundation::{NSArray, NSString};
use objc2_quartz_core::{CABasicAnimation, CACurrentMediaTime, CALayer, CATransaction};

use super::VIEW;
use super::surface::Surface;
use crate::host::{after_host, with_host};
use crate::slide;

#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {
    static UIKeyboardWillChangeFrameNotification: &'static NSString;
    static UIKeyboardAnimationDurationUserInfoKey: &'static NSString;
}

/// How long the change a keyboard notification announces takes, in seconds.
fn keyboard_duration(notification: &AnyObject) -> Option<f64> {
    // SAFETY: keyboard notifications carry a `userInfo` dictionary whose duration key holds an
    // `NSNumber`; the key is UIKit's exported constant.
    unsafe {
        let info: Option<Retained<AnyObject>> = msg_send![notification, userInfo];
        let value: Option<Retained<AnyObject>> =
            msg_send![&*info?, objectForKey: UIKeyboardAnimationDurationUserInfoKey];
        Some(msg_send![&*value?, doubleValue])
    }
}

/// Follows the keyboard whenever it starts to move, showing, hiding or changing height.
pub(super) fn observe_keyboard() {
    let changed = RcBlock::new(|notification: NonNull<AnyObject>| {
        // SAFETY: the center passes a live `NSNotification`.
        let duration = keyboard_duration(unsafe { notification.as_ref() }).unwrap_or(0.5);
        after_host(move || {
            let view = VIEW.with_borrow(Clone::clone);
            if view.is_some_and(|view| !view.slide_with_keyboard() && view.follow_for(duration)) {
                with_host(|host| host.woken());
            }
        });
    });
    // SAFETY: `defaultCenter` returns the shared center, and
    // `addObserverForName:object:queue:usingBlock:` takes a name, an optional sender, an
    // optional queue and a block taking the notification; the returned token is kept for as
    // long as the app runs, which keeps the observer registered.
    unsafe {
        let center: Retained<AnyObject> = msg_send![class!(NSNotificationCenter), defaultCenter];
        let main: Retained<AnyObject> = msg_send![class!(NSOperationQueue), mainQueue];
        let token: Retained<AnyObject> = msg_send![
            &*center,
            addObserverForName: UIKeyboardWillChangeFrameNotification,
            object: Option::<&AnyObject>::None,
            queue: &*main,
            usingBlock: &*changed
        ];
        OBSERVERS.with_borrow_mut(|observers| observers.push(token));
    }
}

/// Whether the keyboard is on its way, for `refresh` to follow.
pub fn keyboard_moves() -> bool {
    VIEW.with_borrow(|view| {
        let until = view.as_ref().map(|view| view.ivars().until.get());
        until.is_some_and(|until| until != 0.0)
    })
}

thread_local! {
    static OBSERVERS: RefCell<Vec<Retained<AnyObject>>> = const { RefCell::new(Vec::new()) };
}

impl Surface {
    /// Adds a view that UIKit keeps under the keyboard's top, sliding with the keyboard.
    pub(super) fn add_probe(&self) {
        // SAFETY: plain UIKit and Auto Layout calls with these signatures, on objects created
        // here or getters of this view; the constraints are activated together.
        unsafe {
            let probe: Retained<AnyObject> = msg_send![class!(UIView), new];
            let _: () = msg_send![&*probe, setUserInteractionEnabled: false];
            let _: () = msg_send![&*probe, setTranslatesAutoresizingMaskIntoConstraints: false];
            let _: () = msg_send![self, addSubview: &*probe];
            let guide: Retained<AnyObject> = msg_send![self, keyboardLayoutGuide];
            let anchor = |of: &AnyObject, side: objc2::runtime::Sel| -> Retained<AnyObject> {
                msg_send![of, performSelector: side]
            };
            let pin = |side, to: &AnyObject| -> Retained<AnyObject> {
                let from = anchor(&probe, side);
                let to = anchor(to, side);
                msg_send![&*from, constraintEqualToAnchor: &*to]
            };
            let width: Retained<AnyObject> = msg_send![&*probe, widthAnchor];
            let none: Retained<AnyObject> =
                msg_send![&*width, constraintEqualToConstant: CGFloat::from(0.0)];
            let constraints = NSArray::from_retained_slice(&[
                pin(sel!(topAnchor), &guide),
                pin(sel!(bottomAnchor), self),
                pin(sel!(leadingAnchor), self),
                none,
            ]);
            let _: () = msg_send![class!(NSLayoutConstraint), activateConstraints: &*constraints];
            self.ivars().probe.replace(Some(probe));
        }
    }

    /// Lays out for where the keyboard ends, and has what moves go with it; `false` if it cannot.
    fn slide_with_keyboard(&self) -> bool {
        let mut slides = false;
        with_host(|host| slides = host.slides());
        let Some([_, end]) = self.probe_heights().filter(|_| slides) else {
            return false;
        };
        let before = self.covered_below();
        self.ivars().until.set(0.0);
        self.cover(end);
        // SAFETY: `UIView` has `layoutIfNeeded`, which takes nothing.
        let lay_out = || -> () { unsafe { msg_send![self, layoutIfNeeded] } };
        let animation = self.keyboard_animation();
        match &animation {
            Some(like) => slide::along(like, self.covered_below() - before, lay_out),
            None => lay_out(),
        }
        let vanishes = animation.is_some_and(|animation| animation.beginTime() != 0.0);
        if vanishes {
            CATransaction::flush();
        }
        true
    }

    /// The last UIKit moved the keyboard by, and the probe pinned to it; it has no time until shown.
    fn keyboard_animation(&self) -> Option<Retained<CABasicAnimation>> {
        let probe = self.ivars().probe.borrow().clone()?;
        // SAFETY: a `UIView` has a `layer`.
        let layer: Retained<CALayer> = unsafe { msg_send![&*probe, layer] };
        let keys = layer.animationKeys()?;
        let moves = keys.iter().filter_map(|key| {
            // SAFETY: the animation is only read and copied, and not changed.
            let animation = unsafe { layer.animationForKey(&key)? };
            let animation = animation.downcast::<CABasicAnimation>().ok()?;
            let path = animation.keyPath()?;
            (path.to_string() == "position").then_some(animation)
        });
        let begins = |animation: &Retained<CABasicAnimation>| match animation.beginTime() {
            0.0 => f64::INFINITY,
            at => at,
        };
        moves.max_by(|one, other| begins(one).total_cmp(&begins(other)))
    }

    /// How much of the view the keyboard and the system cover at its foot.
    fn covered_below(&self) -> CGFloat {
        self.safe_area().bottom.max(self.ivars().keyboard.get())
    }

    /// Has the safe area begin over a keyboard this tall, or where the system has it if it is low.
    fn cover(&self, height: CGFloat) {
        self.set_keyboard(if height > self.safe_area().bottom {
            height
        } else {
            0.0
        });
    }

    fn follow_for(&self, duration: f64) -> bool {
        let until = CACurrentMediaTime() + duration + 0.1;
        self.ivars().until.set(until);
        true
    }

    pub(super) fn follow(&self) {
        let until = self.ivars().until.get();
        if until == 0.0 {
            return;
        }
        let Some([now, end]) = self.probe_heights() else {
            return self.ivars().until.set(0.0);
        };
        if now == end && CACurrentMediaTime() >= until {
            self.ivars().until.set(0.0);
        }
        self.cover(now);
        // SAFETY: `UIView` has `layoutIfNeeded`, which takes nothing.
        unsafe { msg_send![self, layoutIfNeeded] }
    }

    /// How tall the probe is on screen now, and how tall it ends.
    fn probe_heights(&self) -> Option<[CGFloat; 2]> {
        let probe = self.ivars().probe.borrow().clone()?;
        // SAFETY: a `UIView` has a `layer`, whose `presentationLayer` is nil until it is shown;
        // a `CALayer` has a `frame`.
        unsafe {
            let layer: Retained<AnyObject> = msg_send![&*probe, layer];
            let shown: Option<Retained<AnyObject>> = msg_send![&*layer, presentationLayer];
            let end: CGRect = msg_send![&*layer, frame];
            let now: CGRect = match shown {
                Some(shown) => msg_send![&*shown, frame],
                None => end,
            };
            Some([now.size.height, end.size.height])
        }
    }

    fn set_keyboard(&self, covered: CGFloat) {
        if self.ivars().keyboard.replace(covered) != covered {
            // SAFETY: `UIView` has `setNeedsLayout`, which takes nothing.
            let _: () = unsafe { msg_send![self, setNeedsLayout] };
        }
    }
}
