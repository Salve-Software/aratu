//! Follows the keyboard, so that the content moves with it.

use objc2::{DefinedClass, Message};
use objc2_quartz_core::CAMediaTiming;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, AnyProtocol};
use objc2::{class, msg_send, sel};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSString};
use objc2_quartz_core::{CABasicAnimation, CACurrentMediaTime, CALayer, CATransaction};

use super::keyboard_drag::add_dragger;
use super::notifications::observe;
use super::view::AratuView;
use super::{VIEW, View, editor, hidden_keyboard};
use crate::host::turns::each_app;
use crate::host::{after_host, with_host};
use crate::slide;

#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {
    static UIKeyboardWillChangeFrameNotification: &'static NSString;
    static UIKeyboardDidHideNotification: &'static NSString;
    static UIKeyboardAnimationDurationUserInfoKey: &'static NSString;
}

fn keyboard_duration(notification: &AnyObject) -> Option<f64> {
    // SAFETY: the `userInfo` of keyboard notifications has an `NSNumber` for this key.
    unsafe {
        let info: Option<Retained<AnyObject>> = msg_send![notification, userInfo];
        let value: Option<Retained<AnyObject>> =
            msg_send![&*info?, objectForKey: UIKeyboardAnimationDurationUserInfoKey];
        Some(msg_send![&*value?, doubleValue])
    }
}

pub(super) fn observe_keyboard() {
    let changed = RcBlock::new(|notification: NonNull<AnyObject>| {
        // SAFETY: the center passes a live `NSNotification`.
        let duration = keyboard_duration(unsafe { notification.as_ref() }).unwrap_or(0.5);
        each_app(move || {
            await_keyboard();
            after_host(move || keyboard_moves(duration));
        });
    });
    let left = RcBlock::new(|_: NonNull<AnyObject>| {
        each_app(|| after_host(keyboard_left));
    });
    // SAFETY: UIKit has both names.
    let [changes, leaves] = unsafe {
        [
            UIKeyboardWillChangeFrameNotification,
            UIKeyboardDidHideNotification,
        ]
    };
    observe(changes, &changed);
    observe(leaves, &left);
}

// The guide of iOS 18 stays where it is for a keyboard that comes already as the guide is first asked for.
pub(super) fn await_keyboard() {
    if let Some(view) = VIEW.with_borrow(Clone::clone) {
        view.pin_to_keyboard();
    }
}

pub(super) fn takes_text(view: &View) -> bool {
    let Some(protocol) = AnyProtocol::get(c"UITextInput") else {
        return false;
    };
    // SAFETY: a `UIView` has both of these methods, with these types.
    unsafe {
        let above =
            |view: &Retained<View>| -> Option<Retained<View>> { msg_send![&**view, superview] };
        std::iter::successors(Some(view.retain()), above)
            .any(|view| msg_send![&*view, conformsToProtocol: protocol])
    }
}

pub(super) fn keyboard_moves(duration: f64) {
    let Some(view) = VIEW.with_borrow(Clone::clone) else {
        return;
    };
    if !view.ivars().has_dragger.replace(true) {
        add_dragger(&view);
    }
    with_host(|host| host.keyboard_moves());
    let is_at_once = duration == 0.0;
    if is_at_once {
        view.lay_out_guide();
    }
    if let Some([_, covered]) = view.probe_heights() {
        view.keyboard_told(covered);
    }
    if !view.animate_with_keyboard() {
        view.follow_keyboard_for(duration);
        with_host(|host| host.woken());
    }
}

fn keyboard_left() {
    hidden_keyboard::keyboard_left();
    let view = VIEW.with_borrow(Clone::clone);
    if let Some(view) = view.filter(|view| !view.is_keyboard_shown()) {
        view.set_covered_height(0.0);
    }
}

/// Returns whether the keyboard is moving and `refresh` must be called.
pub fn is_keyboard_moving() -> bool {
    VIEW.with_borrow(|view| {
        let until = view.as_ref().map(|view| view.ivars().follow_until.get());
        until.is_some_and(|until| until != 0.0)
    })
}

impl AratuView {
    // UIKit moves the probe with the keyboard, and every frame reads its place. The first use of the
    // guide loads the code of the keyboard, which UIKit has done by now.
    fn pin_to_keyboard(&self) {
        if self.ivars().probe.borrow().is_some() {
            return;
        }
        let covered = self.safe_area().bottom;
        // SAFETY: UIKit methods with these signatures, called on the main thread.
        unsafe {
            let probe: Retained<AnyObject> = msg_send![class!(UIView), new];
            let whole: CGRect = msg_send![self, bounds];
            let at_rest = CGRect {
                origin: CGPoint::new(0.0, whole.size.height - covered),
                size: CGSize::new(0.0, covered),
            };
            let resting = probe.clone();
            let place = RcBlock::new(move || -> () { msg_send![&*resting, setFrame: at_rest] });
            let _: () = msg_send![class!(UIView), performWithoutAnimation: &*place];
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
            let _: () = msg_send![self, layoutIfNeeded];
        }
    }

    fn lay_out_guide(&self) {
        // SAFETY: `UIView` has `layoutIfNeeded`, which takes nothing.
        unsafe { msg_send![self, layoutIfNeeded] }
    }

    fn animate_with_keyboard(&self) -> bool {
        let mut slides = false;
        with_host(|host| slides = host.animates_with_keyboard());
        let Some([_, end]) = self.probe_heights().filter(|_| slides) else {
            return false;
        };
        let before = self.bottom_inset();
        self.ivars().follow_until.set(0.0);
        self.set_covered_height(self.with_row_to_come(end));
        // SAFETY: `UIView` has `layoutIfNeeded`, which takes nothing.
        let lay_out = || -> () { unsafe { msg_send![self, layoutIfNeeded] } };
        let is_gone = end <= self.safe_area().bottom;
        let animation = self.keyboard_animation();
        let like = animation.filter(|animation| self.is_new(animation) || is_gone);
        match &like {
            Some(like) => slide::animate_along(like, self.bottom_inset() - before, lay_out),
            None => lay_out(),
        }
        if is_gone && like.is_some_and(|like| like.beginTime() != 0.0) {
            CATransaction::flush();
        }
        true
    }

    // UIKit adds none for a step that it makes at once, as for a row that comes over the keys.
    fn is_new(&self, animation: &CABasicAnimation) -> bool {
        let last = &self.ivars().last_animation;
        let last = last.replace(Some(animation.retain()));
        let is_last = last.is_some_and(|last| std::ptr::eq(&raw const *last, animation));
        !is_last && animation.beginTime() == 0.0
    }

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

    pub(super) fn is_keyboard_shown(&self) -> bool {
        let covered = self.probe_heights().map(|[_, end]| end);
        covered.is_some_and(|height| height > self.safe_area().bottom)
    }

    pub(super) fn bottom_inset(&self) -> CGFloat {
        self.safe_area()
            .bottom
            .max(self.ivars().keyboard_height.get())
    }

    fn set_covered_height(&self, height: CGFloat) {
        self.set_keyboard_height(if height > self.safe_area().bottom {
            height
        } else {
            0.0
        });
    }

    pub(super) fn take_keyboard_from(&self, above: CGFloat) {
        self.ivars().drags_keyboard.set(true);
        // SAFETY: a `UIView` has the guide, and the guide is asked for the padding it has since iOS 17.
        unsafe {
            let guide: Retained<AnyObject> = msg_send![self, keyboardLayoutGuide];
            let set_padding = sel!(setKeyboardDismissPadding:);
            if msg_send![&*guide, respondsToSelector: set_padding] {
                let _: () = msg_send![&*guide, setKeyboardDismissPadding: above];
            }
        }
    }

    pub(super) fn follow_dragged_keyboard(&self) {
        if !self.ivars().drags_keyboard.get() {
            return;
        }
        // SAFETY: `UIView` has `layoutIfNeeded`, which takes nothing.
        let lay_out = || -> () { unsafe { msg_send![self, layoutIfNeeded] } };
        lay_out();
        if let Some([_, height]) = self.probe_heights() {
            self.set_covered_height(height);
            lay_out();
        }
    }

    fn follow_keyboard_for(&self, duration: f64) {
        let until = CACurrentMediaTime() + duration + 0.1;
        self.ivars().follow_until.set(until);
        self.ivars().follow_from.set(self.bottom_inset());
    }

    pub(super) fn follow_keyboard(&self) {
        let until = self.ivars().follow_until.get();
        if until == 0.0 {
            return;
        }
        let Some([now, end]) = self.guide_heights() else {
            return self.ivars().follow_until.set(0.0);
        };
        if now == end && CACurrentMediaTime() >= until {
            self.ivars().follow_until.set(0.0);
        }
        let whole = self.ivars().follow_from.get() - end;
        let part_left = if now == end { 0.0 } else { (now - end) / whole };
        let covered = now + editor::bar_to_come() * (1.0 - part_left.clamp(0.0, 1.0));
        self.set_covered_height(self.with_row_to_come(covered));
        // SAFETY: `UIView` has `layoutIfNeeded`, which takes nothing.
        unsafe { msg_send![self, layoutIfNeeded] }
    }

    fn probe_heights(&self) -> Option<[CGFloat; 2]> {
        let heights = self.guide_heights()?;
        Some(heights.map(|height| height + editor::bar_to_come()))
    }

    fn guide_heights(&self) -> Option<[CGFloat; 2]> {
        let probe = self.ivars().probe.borrow().clone()?;
        // SAFETY: `UIView` and `CALayer` have these getters, with these types.
        unsafe {
            let layer: Retained<AnyObject> = msg_send![&*probe, layer];
            let shown: Option<Retained<AnyObject>> = msg_send![&*layer, presentationLayer];
            let end: CGRect = msg_send![&*layer, frame];
            let now = shown.map(|shown| -> CGRect { msg_send![&*shown, frame] });
            let at_rest = self.safe_area().bottom;
            Some([now.map_or(at_rest, |now| now.size.height), end.size.height])
        }
    }

    fn set_keyboard_height(&self, covered: CGFloat) {
        if self.ivars().keyboard_height.replace(covered) != covered {
            // SAFETY: `UIView` has `setNeedsLayout`, which takes nothing.
            let _: () = unsafe { msg_send![self, setNeedsLayout] };
        }
    }
}
