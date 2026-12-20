use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int};
use std::ptr::NonNull;

use block2::RcBlock;

use objc2::encode::{Encode, Encoding};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, NSObject, NSObjectProtocol};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, extern_class,
    extern_protocol, msg_send,
};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSString};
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

/// A key the view reports beyond the text it types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyPress {
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Enter,
    Escape,
    Tab,
    Character(char),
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

/// Shift, Option and Command, as held with a key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyModifiers {
    pub shift: bool,
    pub alt: bool,
    pub command: bool,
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
    /// Text typed while the view takes text.
    fn text(&mut self, text: String) {
        let _ = text;
    }
    fn key(&mut self, key: KeyPress, modifiers: KeyModifiers) {
        let _ = (key, modifiers);
    }
    /// What VoiceOver may read, in reading order.
    fn access(&mut self) -> Vec<AccessItem> {
        Vec::new()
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
    static UIKeyboardWillHideNotification: &'static NSString;
    static UIKeyboardFrameEndUserInfoKey: &'static NSString;
}

/// The keyboard's frame at the end of the change a notification announces, in screen points.
fn keyboard_frame(notification: &AnyObject) -> Option<CGRect> {
    // SAFETY: keyboard notifications carry a `userInfo` dictionary whose end-frame key holds
    // an `NSValue` of a `CGRect`; the key is UIKit's exported constant.
    unsafe {
        let info: Option<Retained<AnyObject>> = msg_send![notification, userInfo];
        let value: Option<Retained<AnyObject>> =
            msg_send![&*info?, objectForKey: UIKeyboardFrameEndUserInfoKey];
        Some(msg_send![&*value?, CGRectValue])
    }
}

/// Follows the keyboard: how far it covers the view joins the bottom of the safe area.
fn observe_keyboard() {
    let changed = RcBlock::new(|notification: NonNull<AnyObject>| {
        // SAFETY: the center passes a live `NSNotification`.
        let frame = keyboard_frame(unsafe { notification.as_ref() });
        VIEW.with_borrow(|view| {
            if let (Some(view), Some(frame)) = (view, frame) {
                view.cover_with_keyboard(frame);
            }
        });
    });
    let hidden = RcBlock::new(|_: NonNull<AnyObject>| {
        VIEW.with_borrow(|view| {
            if let Some(view) = view {
                view.uncover();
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
        for (name, block) in [
            (UIKeyboardWillChangeFrameNotification, &changed),
            (UIKeyboardWillHideNotification, &hidden),
        ] {
            let token: Retained<AnyObject> = msg_send![
                &*center,
                addObserverForName: name,
                object: Option::<&AnyObject>::None,
                queue: &*main,
                usingBlock: &**block
            ];
            OBSERVERS.with_borrow_mut(|observers| observers.push(token));
        }
    }
}

/// Shows the keyboard and has the view take the text typed, or stops it; on the main thread.
pub fn take_text(taking: bool) {
    VIEW.with_borrow(|view| {
        let Some(view) = view else { return };
        // SAFETY: `UIResponder` has both methods, which take nothing and return a `BOOL`.
        let _: bool = unsafe {
            match taking {
                true => msg_send![&**view, becomeFirstResponder],
                false => msg_send![&**view, resignFirstResponder],
            }
        };
    });
}

/// The key of a HID keyboard usage, for the keys `UIKeyInput` does not deliver.
fn key_of_usage(usage: isize) -> Option<KeyPress> {
    Some(match usage {
        0x4F => KeyPress::Right,
        0x50 => KeyPress::Left,
        0x51 => KeyPress::Down,
        0x52 => KeyPress::Up,
        0x4A => KeyPress::Home,
        0x4D => KeyPress::End,
        0x29 => KeyPress::Escape,
        0x4C => KeyPress::Delete,
        _ => return None,
    })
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
    unsafe trait UITextInputTraits: NSObjectProtocol + MainThreadOnly {}
);

extern_protocol!(
    #[allow(clippy::missing_safety_doc)]
    // SAFETY: UIKit's protocol of this name inherits from `UITextInputTraits`.
    unsafe trait UIKeyInput: UITextInputTraits {}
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

        #[unsafe(method(canBecomeFirstResponder))]
        fn can_become_first_responder(&self) -> bool {
            true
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

        #[unsafe(method(pressesBegan:withEvent:))]
        fn presses_began(&self, presses: &AnyObject, event: Option<&AnyObject>) {
            if !self.press(presses) {
                // SAFETY: `UIResponder` implements this method with this signature.
                let _: () = unsafe { msg_send![super(self), pressesBegan: presses, withEvent: event] };
            }
        }
    }

    unsafe impl NSObjectProtocol for Surface {}

    unsafe impl UITextInputTraits for Surface {}

    unsafe impl UIKeyInput for Surface {
        #[unsafe(method(hasText))]
        fn has_text(&self) -> bool {
            true
        }

        #[unsafe(method(insertText:))]
        fn insert_text(&self, text: &NSString) {
            let text = text.to_string();
            match text.as_str() {
                "\n" | "\r" => {
                    with_host(|host| host.key(KeyPress::Enter, KeyModifiers::default()));
                }
                "\t" => with_host(|host| host.key(KeyPress::Tab, KeyModifiers::default())),
                _ => with_host(|host| host.text(text)),
            }
        }

        #[unsafe(method(deleteBackward))]
        fn delete_backward(&self) {
            with_host(|host| host.key(KeyPress::Backspace, KeyModifiers::default()));
        }
    }
);

/// The geometry last reported, and how far the keyboard covers the view from its bottom edge.
#[derive(Default)]
struct SurfaceState {
    geometry: Cell<Option<Geometry>>,
    keyboard: Cell<CGFloat>,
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

    fn cover_with_keyboard(&self, frame: CGRect) {
        // SAFETY: `UIView` has `bounds` and `convertRect:fromView:`, which with nil converts
        // from the window, whose coordinates are the screen's for a full-screen window.
        let (bounds, frame): (CGRect, CGRect) = unsafe {
            (
                msg_send![self, bounds],
                msg_send![self, convertRect: frame, fromView: Option::<&AnyObject>::None],
            )
        };
        let bottom = bounds.origin.y + bounds.size.height;
        let covered = (bottom - frame.origin.y).clamp(0.0, bounds.size.height);
        self.set_keyboard(covered);
    }

    fn uncover(&self) {
        self.set_keyboard(0.0);
    }

    fn set_keyboard(&self, covered: CGFloat) {
        if self.ivars().keyboard.replace(covered) != covered {
            // SAFETY: `UIView` has `setNeedsLayout`, which takes nothing.
            let _: () = unsafe { msg_send![self, setNeedsLayout] };
        }
    }

    /// Reports a hardware key `UIKeyInput` does not deliver: arrows and the like, and shortcuts
    /// with Command. `false` leaves the press to UIKit.
    fn press(&self, presses: &AnyObject) -> bool {
        // SAFETY: `presses` is the `NSSet` of `UIPress` UIKit passes to `pressesBegan:withEvent:`;
        // `anyObject` returns one of them or nil, a press has a `key` that may be nil, and a
        // `UIKey` has `keyCode`, `modifierFlags` and `charactersIgnoringModifiers`.
        unsafe {
            let press: Option<Retained<AnyObject>> = msg_send![presses, anyObject];
            let Some(press) = press else { return false };
            let key: Option<Retained<AnyObject>> = msg_send![&*press, key];
            let Some(key) = key else { return false };
            let usage: isize = msg_send![&*key, keyCode];
            let flags: isize = msg_send![&*key, modifierFlags];
            let modifiers = KeyModifiers {
                shift: flags & (1 << 17) != 0,
                alt: flags & (1 << 19) != 0,
                command: flags & (1 << 20) != 0,
            };
            let typed = match modifiers.command {
                true => {
                    let characters: Retained<NSString> =
                        msg_send![&*key, charactersIgnoringModifiers];
                    characters
                        .to_string()
                        .chars()
                        .next()
                        .map(KeyPress::Character)
                }
                false => None,
            };
            let Some(pressed) = key_of_usage(usage).or(typed) else {
                return false;
            };
            with_host(|host| host.key(pressed, modifiers));
            true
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
