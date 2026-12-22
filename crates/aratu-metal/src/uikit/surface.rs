//! The view all is drawn in, which takes touches and hears of its size.

use objc2::DefinedClass;
use std::cell::{Cell, RefCell};
use std::ptr::NonNull;

use objc2::encode::{Encode, Encoding};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{MainThreadOnly, class, define_class, extern_protocol, msg_send};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect};
use objc2_foundation::NSArray;
use raw_window_handle::{RawWindowHandle, UiKitWindowHandle};

use super::access::ACCESS;
use super::{Responder, View, editor, menu};
use crate::host::{Geometry, TouchPhase, ask, tell, with_host};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct EdgeInsets {
    pub(super) top: CGFloat,
    pub(super) left: CGFloat,
    pub(super) bottom: CGFloat,
    pub(super) right: CGFloat,
}

// SAFETY: `UIEdgeInsets` is a C struct of four `CGFloat` in this order.
unsafe impl Encode for EdgeInsets {
    const ENCODING: Encoding = Encoding::Struct("UIEdgeInsets", &[CGFloat::ENCODING; 4]);
}

extern_protocol!(
    #[allow(clippy::missing_safety_doc)]
    // SAFETY: UIKit's protocol of this name inherits from `NSObject`.
    unsafe trait UITextFieldDelegate: NSObjectProtocol + MainThreadOnly {}
);

extern_protocol!(
    #[allow(clippy::missing_safety_doc)]
    // SAFETY: UIKit's protocol of this name inherits from `UIScrollViewDelegate`, all optional.
    unsafe trait UITextViewDelegate: NSObjectProtocol + MainThreadOnly {}
);

extern_protocol!(
    #[allow(clippy::missing_safety_doc)]
    // SAFETY: UIKit's protocol of this name inherits from `NSObject`.
    unsafe trait UIEditMenuInteractionDelegate: NSObjectProtocol + MainThreadOnly {}
);

define_class!(
    // SAFETY: `UIView` may be subclassed, and `Surface` has no `Drop`.
    #[unsafe(super(View, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuView"]
    #[ivars = SurfaceState]
    pub(super) struct Surface;

    impl Surface {
        #[unsafe(method_id(initWithFrame:))]
        fn init_with_frame(this: Allocated<Self>, frame: CGRect) -> Option<Retained<Self>> {
            let this = this.set_ivars(SurfaceState::default());
            // SAFETY: `initWithFrame:` is the designated initializer of `UIView`.
            unsafe { msg_send![super(this), initWithFrame: frame] }
        }

        #[unsafe(method(layoutSubviews))]
        fn layout_subviews(&self) {
            // SAFETY: `UIView` implements `layoutSubviews`, `bounds`, `safeAreaInsets` and
            // `traitCollection` with these signatures, a `UITraitCollection` has a
            // `displayScale` and a `userInterfaceStyle`, of which 2 is dark, and `UIFontMetrics`
            // scales a value for the text size those traits ask for.
            let (bounds, scale, safe, style, text): (CGRect, CGFloat, EdgeInsets, isize, CGFloat) = unsafe {
                let _: () = msg_send![super(self), layoutSubviews];
                let traits: Retained<AnyObject> = msg_send![self, traitCollection];
                let metrics: Retained<AnyObject> = msg_send![class!(UIFontMetrics), defaultMetrics];
                (
                    msg_send![self, bounds],
                    msg_send![&*traits, displayScale],
                    msg_send![self, safeAreaInsets],
                    msg_send![&*traits, userInterfaceStyle],
                    msg_send![
                        &*metrics,
                        scaledValueForValue: 100.0 as CGFloat,
                        compatibleWithTraitCollection: &*traits
                    ],
                )
            };
            let bottom = safe.bottom.max(self.ivars().keyboard.get());
            let geometry = Geometry {
                width: (bounds.size.width * scale).round() as u32,
                height: (bounds.size.height * scale).round() as u32,
                scale: scale as f32,
                safe_area: [safe.top, safe.right, bottom, safe.left].map(|side| side as f32),
                dark: style == 2,
                text_scale: (text / 100.0) as f32,
            };
            if geometry.width == 0 || geometry.height == 0 {
                return;
            }
            match self.ivars().geometry.replace(Some(geometry)) {
                Some(shown) if shown == geometry => {}
                Some(_) => with_host(|host| host.resized(geometry)),
                None => {
                    let view = NonNull::from(self).cast();
                    let handle = RawWindowHandle::UiKit(UiKitWindowHandle::new(view));
                    with_host(|host| host.attached(handle, geometry));
                }
            }
        }

        #[unsafe(method(traitCollectionDidChange:))]
        fn traits_changed(&self, before: Option<&AnyObject>) {
            // SAFETY: `UIView` implements both with these signatures.
            unsafe {
                let _: () = msg_send![super(self), traitCollectionDidChange: before];
                let _: () = msg_send![self, setNeedsLayout];
            }
        }

        #[unsafe(method(safeAreaInsetsDidChange))]
        fn safe_area_changed(&self) {
            // SAFETY: `UIView` implements both with these signatures.
            unsafe {
                let _: () = msg_send![super(self), safeAreaInsetsDidChange];
                let _: () = msg_send![self, setNeedsLayout];
            }
        }

        #[unsafe(method(touchesBegan:withEvent:))]
        fn touches_began(&self, touches: &AnyObject, _event: Option<&AnyObject>) {
            self.touch(TouchPhase::Began, touches);
        }

        #[unsafe(method(touchesMoved:withEvent:))]
        fn touches_moved(&self, touches: &AnyObject, _event: Option<&AnyObject>) {
            self.touch(TouchPhase::Moved, touches);
        }

        #[unsafe(method(touchesEnded:withEvent:))]
        fn touches_ended(&self, touches: &AnyObject, _event: Option<&AnyObject>) {
            self.touch(TouchPhase::Ended, touches);
        }

        #[unsafe(method(touchesCancelled:withEvent:))]
        fn touches_cancelled(&self, touches: &AnyObject, _event: Option<&AnyObject>) {
            self.touch(TouchPhase::Cancelled, touches);
        }

        #[unsafe(method_id(hitTest:withEvent:))]
        fn hit_test(&self, point: CGPoint, event: Option<&AnyObject>) -> Option<Retained<View>> {
            let at = [point.x, point.y].map(|at| at as f32);
            let guest = ask(|host| host.guest_at(at)).flatten();
            let hit = guest.and_then(|(guest, at)| guest.hit(at, event));
            // SAFETY: `UIView` implements `hitTest:withEvent:` with this signature.
            hit.or_else(|| unsafe { msg_send![super(self), hitTest: point, withEvent: event] })
        }

        #[unsafe(method(isAccessibilityElement))]
        fn is_accessibility_element(&self) -> bool {
            false
        }

        #[unsafe(method_id(accessibilityElements))]
        fn accessibility_elements(&self) -> Retained<NSArray<AnyObject>> {
            match ACCESS.with_borrow(|known| known.order.clone()) {
                Some(known) => known,
                None => self.build_access(),
            }
        }

        #[unsafe(method(accessibilityPerformEscape))]
        fn escape(&self) -> bool {
            let mut done = false;
            with_host(|host| done = host.back());
            done
        }

        #[unsafe(method(editingChanged))]
        fn editing_changed(&self) {
            editor::report();
        }
    }

    unsafe impl NSObjectProtocol for Surface {}

    unsafe impl UITextFieldDelegate for Surface {
        #[unsafe(method(textFieldDidChangeSelection:))]
        fn selection_changed(&self, _field: &AnyObject) {
            editor::report();
        }

        #[unsafe(method(textFieldShouldReturn:))]
        fn should_return(&self, _field: &AnyObject) -> bool {
            tell(|host| host.finished(true));
            false
        }
    }

    unsafe impl UITextViewDelegate for Surface {
        #[unsafe(method(textViewDidChange:))]
        fn page_changed(&self, _page: &AnyObject) {
            editor::report();
        }

        #[unsafe(method(textViewDidChangeSelection:))]
        fn page_selection_changed(&self, _page: &AnyObject) {
            editor::report();
        }
    }

    unsafe impl UIEditMenuInteractionDelegate for Surface {
        #[unsafe(method(editMenuInteraction:targetRectForConfiguration:))]
        fn menu_target(&self, interaction: &AnyObject, _configuration: &AnyObject) -> CGRect {
            menu::target(interaction)
        }

        #[unsafe(method(editMenuInteraction:willDismissMenuForConfiguration:animator:))]
        fn menu_dismissed(
            &self,
            _interaction: &AnyObject,
            configuration: &AnyObject,
            _animator: &AnyObject,
        ) {
            menu::dismissed(configuration);
        }
    }
);

/// The geometry last reported, and what is needed to follow the keyboard as it slides.
#[derive(Default)]
pub(super) struct SurfaceState {
    geometry: Cell<Option<Geometry>>,
    pub(super) keyboard: Cell<CGFloat>,
    pub(super) probe: RefCell<Option<Retained<AnyObject>>>,
    pub(super) until: Cell<f64>,
    fingers: RefCell<Vec<usize>>,
}

impl Surface {
    pub(super) fn safe_area(&self) -> EdgeInsets {
        // SAFETY: `UIView` has `safeAreaInsets`.
        unsafe { msg_send![self, safeAreaInsets] }
    }

    fn touch(&self, phase: TouchPhase, touches: &AnyObject) {
        // SAFETY: `touches` is the `NSSet` of `UITouch` that UIKit passes to these methods, and
        // `allObjects` the array of them.
        let touches: Retained<NSArray<AnyObject>> = unsafe { msg_send![touches, allObjects] };
        for touch in &touches {
            // SAFETY: `UITouch` has `locationInView:`, which takes a view and returns a point.
            let point: CGPoint = unsafe { msg_send![&*touch, locationInView: self] };
            let finger = self.number_of(&touch, phase);
            with_host(|host| host.touch(phase, Some(finger), point.x as f32, point.y as f32));
        }
    }

    /// The number of a finger, whose touch is one object until it lifts: the first that is free.
    fn number_of(&self, touch: &AnyObject, phase: TouchPhase) -> u32 {
        let touch = std::ptr::from_ref(touch).addr();
        let mut fingers = self.ivars().fingers.borrow_mut();
        let known = fingers.iter().position(|finger| *finger == touch);
        let number = known
            .or_else(|| fingers.iter().position(|finger| *finger == 0))
            .unwrap_or_else(|| {
                fingers.push(0);
                fingers.len() - 1
            });
        fingers[number] = match phase {
            TouchPhase::Began | TouchPhase::Moved => touch,
            TouchPhase::Ended | TouchPhase::Cancelled => 0,
        };
        number as u32
    }
}
