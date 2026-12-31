use objc2::DefinedClass;
use std::cell::{Cell, RefCell};
use std::ptr::NonNull;

use objc2::encode::{Encode, Encoding};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{MainThreadOnly, class, define_class, extern_protocol, msg_send};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect};
#[cfg(hosted)]
use objc2_foundation::NSString;
use objc2_foundation::{NSArray, NSSet};
use objc2_quartz_core::CABasicAnimation;
use raw_window_handle::{RawWindowHandle, UiKitWindowHandle};

#[cfg(hosted)]
use super::hosted::{self, Around};
use super::keyboard_row::KeyboardRow;
#[cfg(hosted)]
use super::status_bar;
use super::{Responder, VIEW, View, app_of, bars, drags, editor, keyboard, menu, pen};
use crate::clock::instant;
#[cfg(hosted)]
use crate::host::AppState;
use crate::host::{Geometry, Preferences, Touch, TouchPhase, ask_host, notify_host, with_host};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct EdgeInsets {
    pub(super) top: CGFloat,
    pub(super) left: CGFloat,
    pub(super) bottom: CGFloat,
    pub(super) right: CGFloat,
}

impl EdgeInsets {
    pub(super) fn at_least(self, other: Self) -> Self {
        Self {
            top: self.top.max(other.top),
            left: self.left.max(other.left),
            bottom: self.bottom.max(other.bottom),
            right: self.right.max(other.right),
        }
    }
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
    #[ivars = ViewState]
    pub(super) struct AratuView;

    impl AratuView {
        #[unsafe(method_id(initWithFrame:))]
        fn init_with_frame(this: Allocated<Self>, frame: CGRect) -> Option<Retained<Self>> {
            let this = this.set_ivars(ViewState::default());
            // SAFETY: `initWithFrame:` is the designated initializer of `UIView`.
            unsafe { msg_send![super(this), initWithFrame: frame] }
        }

        #[unsafe(method(layoutSubviews))]
        fn layout_subviews(&self) {
            // SAFETY: UIKit methods with these signatures, called on the main thread.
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
            let Some(_turn) = app_of(self).begin_turn() else {
                return app_of(self).run_soon(request_layout);
            };
            #[cfg(hosted)]
            status_bar::share_taps(self);
            let safe = bars::insets_with_bars(bounds.size, safe);
            let bottom = safe.bottom.max(self.ivars().keyboard_height.get());
            let geometry = Geometry {
                width: (bounds.size.width * scale).round() as u32,
                height: (bounds.size.height * scale).round() as u32,
                scale: scale as f32,
                safe_area: [safe.top, safe.right, bottom, safe.left].map(|side| side as f32),
                bottom_bar: safe.bottom as f32,
                dark: style == 2,
                text_scale: (text / 100.0) as f32,
                preferences: self.ivars().preferences.get(),
            };
            if geometry.width == 0 || geometry.height == 0 {
                return;
            }
            match self.ivars().geometry.replace(Some(geometry)) {
                Some(shown) if shown == geometry => {}
                Some(_) => with_host(|host| host.resized(geometry)),
                None => {
                    #[cfg(hosted)]
                    self.start_app();
                    let view = NonNull::from(self).cast();
                    let handle = RawWindowHandle::UiKit(UiKitWindowHandle::new(view));
                    with_host(|host| host.attached(handle, geometry));
                    #[cfg(hosted)]
                    self.tell_first_state();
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
        fn touches_began(&self, touches: &AnyObject, event: Option<&AnyObject>) {
            let Some(_turn) = app_of(self).begin_turn() else { return };
            self.touch(TouchPhase::Began, touches, event);
        }

        #[unsafe(method(touchesMoved:withEvent:))]
        fn touches_moved(&self, touches: &AnyObject, event: Option<&AnyObject>) {
            let Some(_turn) = app_of(self).begin_turn() else { return };
            self.touch(TouchPhase::Moved, touches, event);
            self.follow_dragged_keyboard();
        }

        #[unsafe(method(touchesEnded:withEvent:))]
        fn touches_ended(&self, touches: &AnyObject, event: Option<&AnyObject>) {
            let Some(_turn) = app_of(self).begin_turn() else { return };
            self.ivars().drags_keyboard.set(false);
            self.touch(TouchPhase::Ended, touches, event);
        }

        #[unsafe(method(touchesCancelled:withEvent:))]
        fn touches_cancelled(&self, touches: &AnyObject, event: Option<&AnyObject>) {
            let Some(_turn) = app_of(self).begin_turn() else { return };
            self.ivars().drags_keyboard.set(false);
            self.touch(TouchPhase::Cancelled, touches, event);
        }

        #[unsafe(method_id(hitTest:withEvent:))]
        fn hit_test(&self, point: CGPoint, event: Option<&AnyObject>) -> Option<Retained<View>> {
            let turn = app_of(self).begin_turn();
            let at = [point.x, point.y].map(|at| at as f32);
            let view = turn.and_then(|_turn| {
                ask_host(|host| host.native_view_at(at).or_else(|| host.glass_at(at))).flatten()
            });
            let hit = view.and_then(|(view, at)| view.hit(at, event));
            if hit.as_deref().is_some_and(keyboard::takes_text)
                && let Some(_turn) = app_of(self).begin_turn()
            {
                keyboard::await_keyboard();
            }
            // SAFETY: `UIView` implements `hitTest:withEvent:` with this signature.
            hit.or_else(|| unsafe { msg_send![super(self), hitTest: point, withEvent: event] })
        }

        #[unsafe(method(isAccessibilityElement))]
        fn is_accessibility_element(&self) -> bool {
            false
        }

        #[unsafe(method_id(accessibilityElements))]
        fn accessibility_elements(&self) -> Retained<NSArray<AnyObject>> {
            let turn = app_of(self).begin_turn();
            turn.map_or_else(NSArray::new, |_turn| self.current_elements())
        }

        #[unsafe(method(accessibilityPerformEscape))]
        fn escape(&self) -> bool {
            let mut done = false;
            if let Some(_turn) = app_of(self).begin_turn() {
                with_host(|host| done = host.go_back());
            }
            done
        }

        #[unsafe(method(editingChanged:))]
        fn editing_changed(&self, field: &AnyObject) {
            let Some(_turn) = app_of(self).begin_turn() else {
                return;
            };
            editor::report_changes_of(field);
        }

        #[unsafe(method(pressReturn:))]
        fn press_return(&self, _button: &AnyObject) {
            if let Some(_turn) = app_of(self).begin_turn() {
                notify_host(|host| host.editing_finished(true));
            }
        }
    }

    unsafe impl NSObjectProtocol for AratuView {}

    unsafe impl UITextFieldDelegate for AratuView {
        #[unsafe(method(textFieldDidChangeSelection:))]
        fn selection_changed(&self, field: &AnyObject) {
            let Some(_turn) = app_of(self).begin_turn() else {
                return;
            };
            editor::report_changes_of(field);
        }

        #[unsafe(method(textFieldDidEndEditing:))]
        fn field_ended(&self, field: &AnyObject) {
            let Some(_turn) = app_of(self).begin_turn() else {
                return;
            };
            editor::focus_left(self, field);
        }

        #[unsafe(method(textFieldShouldReturn:))]
        fn should_return(&self, _field: &AnyObject) -> bool {
            if let Some(_turn) = app_of(self).begin_turn() {
                notify_host(|host| host.editing_finished(true));
            }
            false
        }
    }

    unsafe impl UITextViewDelegate for AratuView {
        #[unsafe(method(textViewDidChange:))]
        fn page_changed(&self, page: &AnyObject) {
            let Some(_turn) = app_of(self).begin_turn() else {
                return;
            };
            editor::report_changes_of(page);
        }

        #[unsafe(method(textViewDidEndEditing:))]
        fn page_ended(&self, page: &AnyObject) {
            let Some(_turn) = app_of(self).begin_turn() else {
                return;
            };
            editor::focus_left(self, page);
        }

        #[unsafe(method(textViewDidChangeSelection:))]
        fn page_selection_changed(&self, page: &AnyObject) {
            let Some(_turn) = app_of(self).begin_turn() else {
                return;
            };
            editor::report_changes_of(page);
        }
    }

    unsafe impl UIEditMenuInteractionDelegate for AratuView {
        #[unsafe(method(editMenuInteraction:targetRectForConfiguration:))]
        fn menu_target(&self, interaction: &AnyObject, _configuration: &AnyObject) -> CGRect {
            let Some(_turn) = app_of(self).begin_turn() else {
                return CGRect::default();
            };
            menu::target_rect(interaction)
        }

        #[unsafe(method(editMenuInteraction:willDismissMenuForConfiguration:animator:))]
        fn menu_dismissed(
            &self,
            _interaction: &AnyObject,
            configuration: &AnyObject,
            _animator: &AnyObject,
        ) {
            let Some(_turn) = app_of(self).begin_turn() else {
                return;
            };
            menu::dismissed(configuration);
        }
    }

    #[cfg(hosted)]
    impl AratuView {
        #[unsafe(method(aratu_setController:))]
        fn controller_set(&self, controller: &AnyObject) {
            self.set_controller(controller);
        }

        #[unsafe(method(aratu_setState:))]
        fn state_set(&self, state: isize) {
            self.set_state(match state {
                0 => AppState::Active,
                1 => AppState::Inactive,
                _ => AppState::Hidden,
            });
        }

        #[unsafe(method(aratu_give:))]
        fn value_given(&self, json: Option<&NSString>) {
            self.give(json);
        }

        #[unsafe(method(aratu_setCanLeave:))]
        fn can_leave_set(&self, can_leave: bool) {
            self.set_can_leave(can_leave);
        }

        #[unsafe(method(aratu_hidesBars))]
        fn hides_bars(&self) -> bool {
            let turn = app_of(self).begin_turn();
            turn.is_some_and(|_turn| bars::are_hidden())
        }

        #[unsafe(method(aratu_statusBarStyle))]
        fn status_bar_style(&self) -> isize {
            let turn = app_of(self).begin_turn();
            turn.map_or(0, |_turn| bars::style())
        }

        #[unsafe(method(aratu_takesDragFrom:to:))]
        fn takes_drag(&self, at: CGPoint, to: CGPoint) -> bool {
            let turn = app_of(self).begin_turn();
            turn.is_some_and(|_turn| hosted::takes_drag(at, to))
        }

        #[unsafe(method(aratu_lowOnMemory))]
        fn low_on_memory(&self) {
            app_of(self).run_soon(|| notify_host(|host| host.memory_warning()));
        }

        #[unsafe(method(aratu_close))]
        fn closed(&self) {
            self.close();
        }
    }
);

#[derive(Default)]
pub(super) struct ViewState {
    geometry: Cell<Option<Geometry>>,
    pub(super) preferences: Cell<Preferences>,
    pub(super) keyboard_height: Cell<CGFloat>,
    pub(super) probe: RefCell<Option<Retained<AnyObject>>>,
    pub(super) follow_until: Cell<f64>,
    pub(super) follow_from: Cell<CGFloat>,
    pub(super) last_animation: RefCell<Option<Retained<CABasicAnimation>>>,
    pub(super) has_dragger: Cell<bool>,
    pub(super) drags_keyboard: Cell<bool>,
    pub(super) row: KeyboardRow,
    pub(super) update_link: RefCell<Option<Retained<AnyObject>>>,
    fingers: RefCell<Vec<usize>>,
    touches_on_glass: RefCell<Vec<Retained<AnyObject>>>,
    #[cfg(hosted)]
    pub(super) around: Around,
}

pub(super) fn request_layout() {
    if let Some(view) = VIEW.with_borrow(Clone::clone) {
        // SAFETY: `UIView` has `setNeedsLayout`, which takes nothing.
        let _: () = unsafe { msg_send![&*view, setNeedsLayout] };
    }
}

impl AratuView {
    pub(super) fn safe_area(&self) -> EdgeInsets {
        // SAFETY: `UIView` has `safeAreaInsets`.
        unsafe { msg_send![self, safeAreaInsets] }
    }

    fn touch(&self, phase: TouchPhase, touches: &AnyObject, event: Option<&AnyObject>) {
        // SAFETY: `touches` is an `NSSet` of `UITouch`.
        let touches: Retained<NSArray<AnyObject>> = unsafe { msg_send![touches, allObjects] };
        for touch in &touches {
            self.note_touch_on_glass(&touch, phase);
            let finger = self.finger_number(std::ptr::from_ref(&*touch).addr(), phase);
            let draws = || ask_host(|host| host.follows_closely(finger)) == Some(true);
            if let Some(event) = event.filter(|_| phase == TouchPhase::Moved && draws()) {
                let points = pen::points_of(&touch, event, self);
                with_host(|host| host.traced(finger, &points));
                continue;
            }
            // SAFETY: `UITouch` has both, and `locationInView:` takes a view.
            let (point, time): (CGPoint, f64) = unsafe {
                (
                    msg_send![&*touch, locationInView: self],
                    msg_send![&*touch, timestamp],
                )
            };
            let touch = Touch {
                phase,
                finger: Some(finger),
                at: [point.x, point.y].map(|at| at as f32),
                time: instant(time),
            };
            with_host(|host| host.touch(touch));
        }
    }

    fn note_touch_on_glass(&self, touch: &Retained<AnyObject>, phase: TouchPhase) {
        let mut on_glass = self.ivars().touches_on_glass.borrow_mut();
        match phase {
            TouchPhase::Began if !drags::is_on(touch, self) => on_glass.push(touch.clone()),
            TouchPhase::Began | TouchPhase::Moved => {}
            TouchPhase::Ended | TouchPhase::Cancelled => {
                let is_other = |other: &Retained<AnyObject>| {
                    Retained::as_ptr(other) != Retained::as_ptr(touch)
                };
                on_glass.retain(is_other);
            }
        }
    }

    // UIKit gives a touch to the view that it began on until its end, also once that has left the window
    // and nothing is around it any more.
    pub(super) fn cancel_touches_on_glass_that_left(&self) {
        let on_glass = self.ivars().touches_on_glass.borrow().clone();
        for touch in on_glass {
            // SAFETY: a `UITouch`, whose `view` is a `UIView` or nothing, which has `window`.
            let window: Option<Retained<AnyObject>> = unsafe {
                let view: Option<Retained<View>> = msg_send![&*touch, view];
                view.and_then(|view| msg_send![&*view, window])
            };
            if window.is_none() {
                let gone = NSSet::from_retained_slice(&[touch]);
                let event = Option::<&AnyObject>::None;
                // SAFETY: this view has it, with a set of `UITouch`.
                let _: () = unsafe { msg_send![self, touchesCancelled: &*gone, withEvent: event] };
            }
        }
    }

    pub(super) fn follows(&self, touch: usize) -> bool {
        self.finger_of(touch).is_some()
    }

    pub(super) fn finger_of(&self, touch: usize) -> Option<u32> {
        let fingers = self.ivars().fingers.borrow();
        let number = fingers.iter().position(|finger| *finger == touch)?;
        Some(number as u32)
    }

    pub(super) fn finger_number(&self, touch: usize, phase: TouchPhase) -> u32 {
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
