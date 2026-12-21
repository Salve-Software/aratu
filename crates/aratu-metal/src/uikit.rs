use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int};
use std::ptr::NonNull;

use block2::RcBlock;

use objc2::encode::{Encode, Encoding};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, NSObject, NSObjectProtocol};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, extern_class,
    extern_protocol, msg_send, sel,
};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSString};
use objc2_quartz_core::CACurrentMediaTime;
use raw_window_handle::{RawWindowHandle, UiKitWindowHandle};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchPhase {
    Began,
    Moved,
    Ended,
    Cancelled,
}

/// The view's size in pixels, its display scale and what system UI covers of it, the
/// keyboard included.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    /// The safe area's top, right, bottom and left margins, in points.
    pub safe_area: [f32; 4],
}

/// What a text field holds, with UIKit's offsets, in UTF-16 units: the ends of its selection,
/// and the range an input method is still composing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldText {
    pub text: String,
    pub selection: [i32; 2],
    pub composing: Option<[i32; 2]>,
}

/// How UIKit edits a field: its `UIKeyboardType`, whether it capitalizes sentences and corrects,
/// and whether it hides what is typed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FieldKind {
    pub keyboard: isize,
    pub corrects: bool,
    pub secure: bool,
}

/// An element as VoiceOver reads it: its frame in the view in points, its name, its value and
/// its `UIAccessibilityTraits`.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessItem {
    pub id: u64,
    pub frame: [f32; 4],
    pub label: String,
    pub value: String,
    pub traits: u64,
}

/// What the app's one view tells its owner, always on the main thread.
pub trait Host {
    /// The view has a size for the first time.
    fn attached(&mut self, view: RawWindowHandle, geometry: Geometry);
    fn resized(&mut self, geometry: Geometry);
    /// A touch, in points from the view's top left corner.
    fn touch(&mut self, phase: TouchPhase, x: f32, y: f32);
    /// Some thread called `wake`.
    fn woken(&mut self) {}
    /// The input method changed the field being edited: what it holds now.
    fn edited(&mut self, field: FieldText) {
        let _ = field;
    }
    /// The field being edited got its return key, or Escape.
    fn finished(&mut self, submitted: bool) {
        let _ = submitted;
    }
    /// What VoiceOver may read, in reading order.
    fn access(&mut self) -> Vec<AccessItem> {
        Vec::new()
    }
    /// VoiceOver's escape gesture; `true` when it led somewhere.
    fn back(&mut self) -> bool {
        false
    }
    /// VoiceOver activated an element; `true` when something was done.
    fn activate(&mut self, id: u64) -> bool {
        let _ = id;
        false
    }
}

/// Calls the host's `woken` on the main thread, soon; any thread may call it.
pub fn wake() {
    dispatch2::DispatchQueue::main().exec_async(|| with_host(|host| host.woken()));
}

/// Calls the host's `woken` on the main thread once `delay` has passed.
pub fn wake_after(delay: std::time::Duration) {
    let when = dispatch2::DispatchTime::try_from(delay).unwrap_or(dispatch2::DispatchTime::NOW);
    let _ = dispatch2::DispatchQueue::main().after(when, || with_host(|host| host.woken()));
}

#[repr(C)]
#[derive(Clone, Copy)]
struct EdgeInsets {
    top: CGFloat,
    left: CGFloat,
    bottom: CGFloat,
    right: CGFloat,
}

// SAFETY: `UIEdgeInsets` is a C struct of four `CGFloat` in this order.
unsafe impl Encode for EdgeInsets {
    const ENCODING: Encoding = Encoding::Struct("UIEdgeInsets", &[CGFloat::ENCODING; 4]);
}

thread_local! {
    static HOST: RefCell<Option<Box<dyn Host>>> = const { RefCell::new(None) };
    static VIEW: RefCell<Option<Retained<Surface>>> = const { RefCell::new(None) };
    static OBSERVERS: RefCell<Vec<Retained<AnyObject>>> = const { RefCell::new(Vec::new()) };
    static ACCESS: RefCell<Option<Retained<NSArray<AccessElement>>>> = const { RefCell::new(None) };
    static EDITOR: RefCell<Option<Retained<Editor>>> = const { RefCell::new(None) };
}

#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {
    fn UIAccessibilityIsVoiceOverRunning() -> bool;
    fn UIAccessibilityPostNotification(notification: u32, argument: Option<&AnyObject>);
    static UIAccessibilityLayoutChangedNotification: u32;
}

/// Drops the elements VoiceOver was given and, when it runs, tells it to ask again.
pub fn access_changed() {
    ACCESS.set(None);
    // SAFETY: both are plain UIKit functions callable on the main thread; the notification is
    // UIKit's exported constant and takes no argument.
    unsafe {
        if UIAccessibilityIsVoiceOverRunning() {
            UIAccessibilityPostNotification(UIAccessibilityLayoutChangedNotification, None);
        }
    }
}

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
fn observe_keyboard() {
    let changed = RcBlock::new(|notification: NonNull<AnyObject>| {
        // SAFETY: the center passes a live `NSNotification`.
        let duration = keyboard_duration(unsafe { notification.as_ref() }).unwrap_or(0.5);
        if let Some(view) = VIEW.with_borrow(Clone::clone) {
            view.follow_for(duration);
        }
        tell(|host| host.woken());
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

/// Brings the bottom of the safe area to where the keyboard is now, while it moves. Called
/// before each frame and outside the host, which hears of a change; `true` until it stops.
pub fn follow_keyboard() -> bool {
    VIEW.with_borrow(Clone::clone)
        .is_some_and(|view| view.follow())
}

/// Edits a field in a native one over it, which the user does not see: its text, its font's size
/// in points and the frame of its text in the view. The first time it brings the keyboard up. On
/// the main thread.
pub fn edit(field: &FieldText, kind: FieldKind, frame: [f32; 4], size: f32) {
    let editor = EDITOR.with_borrow(Clone::clone);
    let editor = match editor {
        Some(editor) => editor,
        None => {
            let Some(view) = VIEW.with_borrow(Clone::clone) else {
                return;
            };
            let Some(editor) = Editor::over(&view) else {
                return;
            };
            EDITOR.set(Some(editor.clone()));
            editor
        }
    };
    editor.hold(field, kind, frame, size);
}

/// Stops editing and puts the keyboard away; on the main thread.
pub fn stop_editing() {
    if let Some(editor) = EDITOR.with_borrow(Clone::clone) {
        editor.release();
    }
}

fn with_host(f: impl FnOnce(&mut dyn Host)) {
    HOST.with_borrow_mut(|host| {
        if let Some(host) = host {
            f(host.as_mut());
        }
    });
}

extern_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UIResponder"]
    struct Responder;
);

extern_class!(
    #[unsafe(super(Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UIView"]
    struct View;
);

extern_protocol!(
    #[allow(clippy::missing_safety_doc)]
    // SAFETY: UIKit's protocol of this name inherits from `NSObject`.
    unsafe trait UIApplicationDelegate: NSObjectProtocol + MainThreadOnly {}
);

extern_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UIAccessibilityElement"]
    struct AccessibilityElement;
);

define_class!(
    // SAFETY: `UIAccessibilityElement` may be subclassed, and `AccessElement` has no `Drop`.
    #[unsafe(super(AccessibilityElement, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuAccessElement"]
    #[ivars = Cell<u64>]
    struct AccessElement;

    impl AccessElement {
        #[unsafe(method(accessibilityActivate))]
        fn activate(&self) -> bool {
            let id = self.ivars().get();
            let mut done = false;
            with_host(|host| done = host.activate(id));
            done
        }
    }
);

impl AccessElement {
    fn new(container: &Surface, item: &AccessItem) -> Option<Retained<Self>> {
        let this = Self::alloc(MainThreadMarker::from(container)).set_ivars(Cell::new(item.id));
        // SAFETY: `initWithAccessibilityContainer:` is the designated initializer of
        // `UIAccessibilityElement`, and the setters take a string, a string, the traits bitmask
        // and a rectangle in the container's coordinates.
        unsafe {
            let this: Option<Retained<Self>> =
                msg_send![super(this), initWithAccessibilityContainer: container];
            let this = this?;
            let [x, y, width, height] = item.frame.map(CGFloat::from);
            let frame = CGRect {
                origin: CGPoint { x, y },
                size: CGSize { width, height },
            };
            let _: () = msg_send![&*this, setAccessibilityLabel: &*NSString::from_str(&item.label)];
            let _: () = msg_send![&*this, setAccessibilityValue: &*NSString::from_str(&item.value)];
            let _: () = msg_send![&*this, setAccessibilityTraits: item.traits];
            let _: () = msg_send![&*this, setAccessibilityFrameInContainerSpace: frame];
            Some(this)
        }
    }
}

extern_protocol!(
    #[allow(clippy::missing_safety_doc)]
    // SAFETY: UIKit's protocol of this name inherits from `NSObject`.
    unsafe trait UITextFieldDelegate: NSObjectProtocol + MainThreadOnly {}
);

extern_protocol!(
    #[allow(clippy::missing_safety_doc)]
    // SAFETY: UIKit's protocol of this name inherits from `NSObject`.
    unsafe trait UISceneDelegate: NSObjectProtocol + MainThreadOnly {}
);

extern_protocol!(
    #[allow(clippy::missing_safety_doc)]
    // SAFETY: UIKit's protocol of this name inherits from `UISceneDelegate`.
    unsafe trait UIWindowSceneDelegate: UISceneDelegate {}
);

define_class!(
    // SAFETY: `UIView` may be subclassed, and `Surface` has no `Drop`.
    #[unsafe(super(View, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuView"]
    #[ivars = SurfaceState]
    struct Surface;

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
            // `traitCollection` with these signatures, and a `UITraitCollection` has a
            // `displayScale`.
            let (bounds, scale, safe): (CGRect, CGFloat, EdgeInsets) = unsafe {
                let _: () = msg_send![super(self), layoutSubviews];
                let traits: Retained<AnyObject> = msg_send![self, traitCollection];
                (
                    msg_send![self, bounds],
                    msg_send![&*traits, displayScale],
                    msg_send![self, safeAreaInsets],
                )
            };
            let bottom = safe.bottom.max(self.ivars().keyboard.get());
            let geometry = Geometry {
                width: (bounds.size.width * scale).round() as u32,
                height: (bounds.size.height * scale).round() as u32,
                scale: scale as f32,
                safe_area: [safe.top, safe.right, bottom, safe.left].map(|side| side as f32),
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

        #[unsafe(method(isAccessibilityElement))]
        fn is_accessibility_element(&self) -> bool {
            false
        }

        #[unsafe(method_id(accessibilityElements))]
        fn accessibility_elements(&self) -> Retained<NSArray<AccessElement>> {
            match ACCESS.with_borrow(Clone::clone) {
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
            report_editor();
        }
    }

    unsafe impl NSObjectProtocol for Surface {}

    unsafe impl UITextFieldDelegate for Surface {
        #[unsafe(method(textFieldDidChangeSelection:))]
        fn selection_changed(&self, _field: &AnyObject) {
            report_editor();
        }

        #[unsafe(method(textFieldShouldReturn:))]
        fn should_return(&self, _field: &AnyObject) -> bool {
            tell(|host| host.finished(true));
            false
        }
    }
);

/// The geometry last reported; how far the keyboard covers the view from its bottom edge; the
/// view UIKit slides with the keyboard, which tells it; and until when to follow, in the time of
/// `CACurrentMediaTime`.
#[derive(Default)]
struct SurfaceState {
    geometry: Cell<Option<Geometry>>,
    keyboard: Cell<CGFloat>,
    probe: RefCell<Option<Retained<AnyObject>>>,
    until: Cell<f64>,
}

impl Surface {
    /// The elements VoiceOver reads, made from what the host exposes and kept until it changes.
    fn build_access(&self) -> Retained<NSArray<AccessElement>> {
        let mut items = Vec::new();
        with_host(|host| items = host.access());
        let elements: Vec<Retained<AccessElement>> = items
            .iter()
            .filter_map(|item| AccessElement::new(self, item))
            .collect();
        let elements = NSArray::from_retained_slice(&elements);
        ACCESS.set(Some(elements.clone()));
        elements
    }

    /// Adds a view with no width from the top of the keyboard to the bottom of this one. UIKit
    /// lays it out inside the keyboard's own animation, so its presentation layer moves with the
    /// keyboard.
    fn add_probe(&self) {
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

    fn follow_for(&self, duration: f64) {
        self.ivars()
            .until
            .set(CACurrentMediaTime() + duration + 0.1);
    }

    fn follow(&self) -> bool {
        if self.ivars().until.get() == 0.0 {
            return false;
        }
        let Some([now, end]) = self.probe_heights() else {
            return false;
        };
        let moving = now != end || CACurrentMediaTime() < self.ivars().until.get();
        if !moving {
            self.ivars().until.set(0.0);
        }
        // SAFETY: `UIView` has `safeAreaInsets`, and `layoutIfNeeded`, which takes nothing.
        unsafe {
            let safe: EdgeInsets = msg_send![self, safeAreaInsets];
            self.set_keyboard(if now > safe.bottom { now } else { 0.0 });
            let _: () = msg_send![self, layoutIfNeeded];
        }
        moving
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

    fn touch(&self, phase: TouchPhase, touches: &AnyObject) {
        // SAFETY: `touches` is the `NSSet` of `UITouch` that UIKit passes to these methods;
        // `anyObject` returns one of them or nil.
        let touch: Option<Retained<AnyObject>> = unsafe { msg_send![touches, anyObject] };
        let Some(touch) = touch else { return };
        // SAFETY: `UITouch` has `locationInView:`, which takes a view and returns a point.
        let point: CGPoint = unsafe { msg_send![&*touch, locationInView: self] };
        with_host(|host| host.touch(phase, point.x as f32, point.y as f32));
    }
}

extern_class!(
    #[unsafe(super(View, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UIControl"]
    struct Control;
);

extern_class!(
    #[unsafe(super(Control, View, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UITextField"]
    struct TextField;
);

/// The HID usage of the Escape key.
const ESCAPE: isize = 0x29;
/// `UIControlEventEditingChanged`.
const EDITING_CHANGED: usize = 1 << 17;

define_class!(
    /// A field the user does not see: the input method, the hardware keyboard, dictation and the
    /// edit shortcuts act on it, and the field the app draws shows what it holds. Keeps what it
    /// was last told or passed on.
    // SAFETY: `UITextField` may be subclassed, and `Editor` has no `Drop`.
    #[unsafe(super(TextField, Control, View, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuEditor"]
    #[ivars = EditorState]
    struct Editor;

    impl Editor {
        #[unsafe(method_id(initWithFrame:))]
        fn init_with_frame(this: Allocated<Self>, frame: CGRect) -> Option<Retained<Self>> {
            let this = this.set_ivars(EditorState::default());
            // SAFETY: `initWithFrame:` is the designated initializer of `UITextField`.
            unsafe { msg_send![super(this), initWithFrame: frame] }
        }

        #[unsafe(method(pointInside:withEvent:))]
        fn point_inside(&self, _point: CGPoint, _event: Option<&AnyObject>) -> bool {
            false
        }

        #[unsafe(method(isAccessibilityElement))]
        fn is_accessibility_element(&self) -> bool {
            false
        }

        #[unsafe(method(pressesBegan:withEvent:))]
        fn presses_began(&self, presses: &AnyObject, event: Option<&AnyObject>) {
            // SAFETY: `presses` is the `NSSet` of `UIPress` UIKit passes here; `anyObject` returns
            // one of them or nil, a press has a `key` that may be nil, and a `UIKey` has a
            // `keyCode`.
            let escaped = unsafe {
                let press: Option<Retained<AnyObject>> = msg_send![presses, anyObject];
                let key: Option<Retained<AnyObject>> = press.and_then(|press| msg_send![&*press, key]);
                key.is_some_and(|key| {
                    let usage: isize = msg_send![&*key, keyCode];
                    usage == ESCAPE
                })
            };
            if escaped {
                return tell(|host| host.finished(false));
            }
            // SAFETY: `UIResponder` implements this method with this signature.
            let _: () = unsafe { msg_send![super(self), pressesBegan: presses, withEvent: event] };
        }
    }
);

/// What the editor was last told or passed on, and the kind of field it is.
#[derive(Default)]
struct EditorState {
    text: RefCell<FieldText>,
    kind: Cell<Option<FieldKind>>,
}

impl Editor {
    /// An editor on top of `view`, which hears its changes: everything in it is clear.
    fn over(view: &Surface) -> Option<Retained<Self>> {
        let editor = Self::alloc(MainThreadMarker::from(view));
        // SAFETY: each call is a UIKit method with this signature: the initializer above, setters
        // of `UITextField` and `UIControl`, `addSubview:` and the target's `editingChanged`,
        // which takes no argument as its selector says.
        unsafe {
            let editor: Option<Retained<Self>> =
                msg_send![editor, initWithFrame: CGRect::default()];
            let editor = editor?;
            let clear: Retained<AnyObject> = msg_send![class!(UIColor), clearColor];
            let _: () = msg_send![&*editor, setTextColor: &*clear];
            let _: () = msg_send![&*editor, setTintColor: &*clear];
            let _: () = msg_send![&*editor, setDelegate: view];
            let _: () = msg_send![
                &*editor,
                addTarget: view,
                action: sel!(editingChanged),
                forControlEvents: EDITING_CHANGED
            ];
            let _: () = msg_send![view, addSubview: &*editor];
            Some(editor)
        }
    }

    /// Puts what the app's field holds in the editor, over it, and takes the keyboard.
    fn hold(&self, field: &FieldText, kind: FieldKind, frame: [f32; 4], size: f32) {
        let [x, y, width, height] = frame.map(CGFloat::from);
        let frame = CGRect {
            origin: CGPoint { x, y },
            size: CGSize { width, height },
        };
        let now = self.state();
        self.become_kind(kind);
        self.ivars().text.replace(FieldText {
            composing: None,
            ..field.clone()
        });
        // SAFETY: setters and getters of `UITextField`, `UIFont`, `UIResponder` and the
        // `UITextInput` protocol `UITextField` implements, with these signatures; a position
        // from an offset outside the text is nil and skipped.
        unsafe {
            let _: () = msg_send![self, setFrame: frame];
            let font: Retained<AnyObject> =
                msg_send![class!(UIFont), systemFontOfSize: CGFloat::from(size)];
            let _: () = msg_send![self, setFont: &*font];
            if now.text != field.text {
                let _: () = msg_send![self, setText: &*NSString::from_str(&field.text)];
            }
            if now.text != field.text || now.selection != field.selection {
                let [from, to] = field.selection;
                self.select(from.min(to), from.max(to));
            }
            let _: bool = msg_send![self, becomeFirstResponder];
        }
    }

    /// Sets the keyboard and what goes with it, and shows it again if it was up for another kind.
    fn become_kind(&self, kind: FieldKind) {
        if self.ivars().kind.replace(Some(kind)) == Some(kind) {
            return;
        }
        // `UITextAutocapitalizationTypeSentences` and None; `UITextAutocorrectionTypeDefault` and
        // No.
        let (capitals, correction): (isize, isize) = if kind.corrects { (2, 0) } else { (0, 1) };
        // SAFETY: setters of `UITextInputTraits` and a method of `UIResponder`, with these
        // signatures.
        unsafe {
            let _: () = msg_send![self, setKeyboardType: kind.keyboard];
            let _: () = msg_send![self, setAutocapitalizationType: capitals];
            let _: () = msg_send![self, setAutocorrectionType: correction];
            let _: () = msg_send![self, setSecureTextEntry: kind.secure];
            let _: () = msg_send![self, reloadInputViews];
        }
    }

    fn release(&self) {
        self.ivars().text.take();
        // SAFETY: `UIResponder` and `UITextField` have these with these signatures.
        unsafe {
            let _: bool = msg_send![self, resignFirstResponder];
            let _: () = msg_send![self, setText: Option::<&NSString>::None];
        }
    }

    /// Selects from one offset to another, in UTF-16 units.
    fn select(&self, from: i32, to: i32) {
        // SAFETY: `UITextField` implements `UITextInput`, whose methods these are; each position
        // or range may be nil, and then nothing is selected.
        unsafe {
            let start: Retained<AnyObject> = msg_send![self, beginningOfDocument];
            let position = |offset: i32| -> Option<Retained<AnyObject>> {
                msg_send![self, positionFromPosition: &*start, offset: offset as isize]
            };
            let (Some(from), Some(to)) = (position(from), position(to)) else {
                return;
            };
            let range: Option<Retained<AnyObject>> =
                msg_send![self, textRangeFromPosition: &*from, toPosition: &*to];
            if let Some(range) = range {
                let _: () = msg_send![self, setSelectedTextRange: &*range];
            }
        }
    }

    fn state(&self) -> FieldText {
        // SAFETY: getters of `UITextField` and of `UITextInput`, which it implements: the text and
        // the ranges may be nil, a range has a start and an end, and offsets are in UTF-16 units.
        unsafe {
            let text: Option<Retained<NSString>> = msg_send![self, text];
            let text = text.map(|text| text.to_string()).unwrap_or_default();
            let start: Retained<AnyObject> = msg_send![self, beginningOfDocument];
            let ends = |range: Option<Retained<AnyObject>>| {
                range.map(|range| {
                    let from: Retained<AnyObject> = msg_send![&*range, start];
                    let to: Retained<AnyObject> = msg_send![&*range, end];
                    [&from, &to].map(|position| {
                        let offset: isize =
                            msg_send![self, offsetFromPosition: &*start, toPosition: &**position];
                        offset as i32
                    })
                })
            };
            let end = text.encode_utf16().count() as i32;
            FieldText {
                selection: ends(msg_send![self, selectedTextRange]).unwrap_or([end, end]),
                composing: ends(msg_send![self, markedTextRange]),
                text,
            }
        }
    }
}

/// Passes on what the editor holds, when it changed since it was last told or passed on.
fn report_editor() {
    let Some(editor) = EDITOR.with_borrow(Clone::clone) else {
        return;
    };
    // SAFETY: `UIResponder` has `isFirstResponder`, which takes nothing.
    let editing: bool = unsafe { msg_send![&*editor, isFirstResponder] };
    let now = editor.state();
    if !editing || *editor.ivars().text.borrow() == now {
        return;
    }
    editor.ivars().text.replace(now.clone());
    tell(move |host| host.edited(now));
}

/// Calls the host now, or soon when the host itself is what caused this: UIKit may answer a call
/// made from inside the host before returning.
fn tell(f: impl FnOnce(&mut dyn Host) + Send + 'static) {
    let busy = HOST.with(|host| host.try_borrow_mut().is_err());
    match busy {
        true => dispatch2::DispatchQueue::main().exec_async(move || with_host(f)),
        false => with_host(f),
    }
}

define_class!(
    // SAFETY: `UIResponder` may be subclassed, and `SceneDelegate` has no `Drop`.
    #[unsafe(super(Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuSceneDelegate"]
    #[ivars = RefCell<Option<Retained<AnyObject>>>]
    struct SceneDelegate;

    impl SceneDelegate {
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Option<Retained<Self>> {
            let this = this.set_ivars(RefCell::new(None));
            // SAFETY: `init` is the designated initializer of `UIResponder`.
            unsafe { msg_send![super(this), init] }
        }
    }

    unsafe impl NSObjectProtocol for SceneDelegate {}

    unsafe impl UISceneDelegate for SceneDelegate {
        #[unsafe(method(scene:willConnectToSession:options:))]
        fn will_connect(&self, scene: &AnyObject, _session: &AnyObject, _options: &AnyObject) {
            let mtm = MainThreadMarker::from(self);
            // SAFETY: UIKit connects a `UIWindowScene` here, which is what
            // `initWithWindowScene:` takes; the other calls are plain UIKit setters and
            // getters with these signatures, on objects created just above.
            unsafe {
                let window: Allocated<AnyObject> = msg_send![class!(UIWindow), alloc];
                let window: Retained<AnyObject> = msg_send![window, initWithWindowScene: scene];
                let bounds: CGRect = msg_send![&*window, bounds];
                let view: Option<Retained<Surface>> =
                    msg_send![Surface::alloc(mtm), initWithFrame: bounds];
                VIEW.set(view.clone());
                if let Some(view) = &view {
                    view.add_probe();
                }
                observe_keyboard();
                let controller: Retained<AnyObject> = msg_send![class!(UIViewController), new];
                let _: () = msg_send![&*controller, setView: view.as_deref()];
                let _: () = msg_send![&*window, setRootViewController: &*controller];
                let _: () = msg_send![&*window, makeKeyAndVisible];
                self.ivars().replace(Some(window));
            }
        }
    }

    unsafe impl UIWindowSceneDelegate for SceneDelegate {}
);

define_class!(
    // SAFETY: `UIResponder` may be subclassed, and `AppDelegate` has no `Drop`.
    #[unsafe(super(Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuAppDelegate"]
    struct AppDelegate;

    unsafe impl NSObjectProtocol for AppDelegate {}

    unsafe impl UIApplicationDelegate for AppDelegate {
        #[unsafe(method(application:didFinishLaunchingWithOptions:))]
        fn did_finish_launching(&self, _app: &AnyObject, _options: Option<&AnyObject>) -> bool {
            true
        }

        #[unsafe(method_id(application:configurationForConnectingSceneSession:options:))]
        fn scene_configuration(
            &self,
            _app: &AnyObject,
            session: &AnyObject,
            _options: &AnyObject,
        ) -> Retained<AnyObject> {
            let delegate: &AnyClass = SceneDelegate::class();
            // SAFETY: `session` is the `UISceneSession` being connected, which has a `role`;
            // `UISceneConfiguration` has this initializer and a `delegateClass` setter.
            unsafe {
                let role: Retained<AnyObject> = msg_send![session, role];
                let configuration: Allocated<AnyObject> =
                    msg_send![class!(UISceneConfiguration), alloc];
                let configuration: Retained<AnyObject> = msg_send![
                    configuration,
                    initWithName: &*NSString::from_str("Default"),
                    sessionRole: &*role
                ];
                let _: () = msg_send![&*configuration, setDelegateClass: delegate];
                configuration
            }
        }
    }
);

#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {
    fn UIApplicationMain(
        argc: c_int,
        argv: *mut *mut c_char,
        principal: Option<&NSString>,
        delegate: Option<&NSString>,
    ) -> c_int;
}

/// Starts the app with one full-screen view that reports to `host`; it never returns.
pub fn run(host: Box<dyn Host>) -> ! {
    HOST.set(Some(host));
    let _ = (SceneDelegate::class(), Surface::class());
    let delegate = NSString::from_str(AppDelegate::class().name().to_str().unwrap_or_default());
    // SAFETY: a null argument vector with a count of zero is accepted, and the delegate
    // class was registered by `AppDelegate::class()` above.
    unsafe { UIApplicationMain(0, std::ptr::null_mut(), None, Some(&delegate)) };
    unreachable!("UIApplicationMain does not return")
}
