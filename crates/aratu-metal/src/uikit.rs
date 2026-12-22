mod editor;
mod loupe;
mod menu;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void};
use std::ptr::NonNull;
use std::sync::OnceLock;
use std::time::Duration;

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
use objc2_quartz_core::{
    CABasicAnimation, CACurrentMediaTime, CALayer, CAMediaTiming, CATransaction,
};
use raw_window_handle::{RawWindowHandle, UiKitWindowHandle};

use crate::slide;

pub use editor::{edit, stop_editing};
pub use loupe::{hide_loupe, show_loupe};
pub use menu::{hide_menu, show_menu};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchPhase {
    Began,
    Moved,
    Ended,
    Cancelled,
}

/// The view's size in pixels, scale, what system UI covers of it, keyboard included, and traits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub safe_area: [f32; 4],
    pub dark: bool,
    pub text_scale: f32,
}

/// What a text field holds: its text, and its selection and composition in UTF-16 units.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldText {
    pub text: String,
    pub selection: [i32; 2],
    pub composing: Option<[i32; 2]>,
}

/// How UIKit edits a field: its `UIKeyboardType`, whether it corrects, hides, wraps or keeps text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FieldKind {
    pub keyboard: isize,
    pub corrects: bool,
    pub secure: bool,
    pub multiline: bool,
    pub read_only: bool,
}

impl FieldKind {
    /// Whether a text view edits it: one with lines, or one that only selects, as text views do.
    pub(crate) fn pages(self) -> bool {
        self.multiline || self.read_only
    }
}

/// An element as VoiceOver reads it, with its frame in points and its `UIAccessibilityTraits`.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessItem {
    pub id: u64,
    pub row: u64,
    pub frame: [f32; 4],
    pub label: String,
    pub value: String,
    pub traits: u64,
}

/// Where the scene stands: in front and taking input, in sight and not taking it, or out of sight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Active,
    Inactive,
    Hidden,
}

/// What the app's one view tells its owner, always on the main thread.
pub trait Host {
    /// The view has a size for the first time.
    fn attached(&mut self, view: RawWindowHandle, geometry: Geometry);
    /// Whether the app has colors for when the system is dark; if not, UIKit stays light for it.
    fn has_dark(&self) -> bool {
        false
    }
    fn resized(&mut self, geometry: Geometry);
    /// A finger, by the number it has until it lifts, in points from the view's top left corner.
    fn touch(&mut self, phase: TouchPhase, finger: u32, x: f32, y: f32);
    /// The display refreshed while the clock runs.
    fn refreshed(&mut self) {}
    /// Some thread called `wake`, or a time asked for came.
    fn woken(&mut self) {}
    /// The time given to `frame_after` came.
    fn frame_due(&mut self) {}
    /// Whether what changes place in the next frame can go along with what UIKit animates.
    fn slides(&self) -> bool {
        false
    }
    /// The input method changed the field being edited: what it holds now.
    fn edited(&mut self, field: FieldText) {
        let _ = field;
    }
    /// The user put away the menu over the text being edited.
    fn menu_closed(&mut self) {}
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
    /// VoiceOver came to an element, which may be half out of sight.
    fn reach(&mut self, id: u64) {
        let _ = id;
    }
    /// VoiceOver asked for a page from the element `at` a place in what it reads.
    fn turn_page(&mut self, at: usize, direction: isize) -> bool {
        let _ = (at, direction);
        false
    }
    /// VoiceOver stepped an element's value up, `true`, or down.
    fn step(&mut self, id: u64, up: bool) {
        let _ = (id, up);
    }
    /// The scene came to the front, went behind something, out of sight, or back.
    fn stands(&mut self, standing: Standing) {
        let _ = standing;
    }
    /// The system is short of memory.
    fn short_of_memory(&mut self) {}
    /// What the system is to keep while the scene is out of sight.
    fn save(&mut self) -> Vec<u8> {
        Vec::new()
    }
    /// What `save` gave the system, when the scene comes back in a new process.
    fn restore(&mut self, saved: &[u8]) {
        let _ = saved;
    }
    /// The system opens the app with a link, maybe before `attached`.
    fn opened(&mut self, link: &str) {
        let _ = link;
    }
}

/// `RTLD_DEFAULT` on Apple systems: look in every image loaded.
const EVERYWHERE: *mut c_void = -2_isize as *mut c_void;
/// `UIUserInterfaceStyleLight`.
const LIGHT: isize = 1;

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

/// `UIAccessibilityTraitToggleButton`, which VoiceOver reads as a switch, from iOS 17; none before.
pub fn toggle_trait() -> u64 {
    static TRAIT: OnceLock<u64> = OnceLock::new();
    *TRAIT.get_or_init(|| {
        // SAFETY: the name is a string that ends, and looking it up changes nothing.
        let found = unsafe { dlsym(EVERYWHERE, c"UIAccessibilityTraitToggleButton".as_ptr()) };
        match found.is_null() {
            true => 0,
            // SAFETY: UIKit's symbol of this name is a `UIAccessibilityTraits`, a 64-bit integer.
            false => unsafe { found.cast::<u64>().read() },
        }
    })
}

/// The type of the activity a scene's state is kept in, and its key in that activity's information.
const KEPT_IN: &str = "dev.aratu.state";

/// Calls the host's `woken` on the main thread, soon; any thread may call it.
pub fn wake() {
    dispatch2::DispatchQueue::main().exec_async(|| with_host(|host| host.woken()));
}

/// Calls the host's `woken` on the main thread once `delay` has passed.
pub fn wake_after(delay: Duration) {
    after(delay, |host| host.woken());
}

/// Calls the host's `frame_due` on the main thread once `delay` has passed.
pub fn frame_after(delay: Duration) {
    after(delay, |host| host.frame_due());
}

fn after(delay: Duration, call: fn(&mut dyn Host)) {
    let when = dispatch2::DispatchTime::try_from(delay).unwrap_or(dispatch2::DispatchTime::NOW);
    let _ = dispatch2::DispatchQueue::main().after(when, move || with_host(call));
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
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
    static AFTER: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(Vec::new()) };
    static VIEW: RefCell<Option<Retained<Surface>>> = const { RefCell::new(None) };
    static OBSERVERS: RefCell<Vec<Retained<AnyObject>>> = const { RefCell::new(Vec::new()) };
    static ACCESS: RefCell<Known> = RefCell::default();
}

/// The elements VoiceOver was given, kept by what they stand for, and in order until that changes.
#[derive(Default)]
struct Known {
    elements: HashMap<(u64, u64), Retained<AccessElement>>,
    order: Option<Retained<NSArray<AccessElement>>>,
}

#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {
    fn UIAccessibilityIsVoiceOverRunning() -> bool;
    fn UIAccessibilityPostNotification(notification: u32, argument: Option<&AnyObject>);
    static UIAccessibilityLayoutChangedNotification: u32;
    static UIAccessibilityScreenChangedNotification: u32;
}

/// What is read changed: who asks for the elements next gets them as they are then.
pub fn access_changed() {
    ACCESS.with_borrow_mut(|known| known.order = None);
}

/// Whether VoiceOver runs.
pub fn is_read_aloud() -> bool {
    // SAFETY: a plain UIKit function callable on the main thread.
    unsafe { UIAccessibilityIsVoiceOverRunning() }
}

/// Tells VoiceOver that another screen came in, which it reads from its first element.
pub fn screen_changed() {
    // SAFETY: a plain UIKit function callable on the main thread; the notification is UIKit's
    // exported constant, and with no argument VoiceOver goes to the first element.
    unsafe { UIAccessibilityPostNotification(UIAccessibilityScreenChangedNotification, None) }
}

/// Tells VoiceOver to ask for the elements again.
pub fn read_again() {
    // SAFETY: a plain UIKit function callable on the main thread; the notification is UIKit's
    // exported constant and takes no argument.
    unsafe { UIAccessibilityPostNotification(UIAccessibilityLayoutChangedNotification, None) }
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

/// Moves the safe area to where the keyboard is and calls the host's `refreshed`, for a clock.
pub fn refresh() {
    if let Some(view) = VIEW.with_borrow(Clone::clone) {
        view.follow();
    }
    with_host(|host| host.refreshed());
}

fn with_host(f: impl FnOnce(&mut dyn Host)) {
    HOST.with_borrow_mut(|host| {
        if let Some(host) = host {
            f(host.as_mut());
        }
    });
    for act in AFTER.take() {
        act();
    }
}

/// Runs `act` once no call of the host is under way: now, or as soon as the one that led here ends.
pub fn after_host(act: impl FnOnce() + 'static) {
    match HOST.with(|host| host.try_borrow_mut().is_err()) {
        true => AFTER.with_borrow_mut(|after| after.push(Box::new(act))),
        false => act(),
    }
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
    #[ivars = (u64, Cell<usize>)]
    struct AccessElement;

    impl AccessElement {
        #[unsafe(method(accessibilityActivate))]
        fn activate(&self) -> bool {
            let mut done = false;
            with_host(|host| done = host.activate(self.ivars().0));
            done
        }

        #[unsafe(method(accessibilityScroll:))]
        fn scroll(&self, direction: isize) -> bool {
            let mut done = false;
            with_host(|host| done = host.turn_page(self.ivars().1.get(), direction));
            done
        }

        #[unsafe(method(accessibilityIncrement))]
        fn increment(&self) {
            let id = self.ivars().0;
            with_host(|host| host.step(id, true));
        }

        #[unsafe(method(accessibilityDecrement))]
        fn decrement(&self) {
            let id = self.ivars().0;
            with_host(|host| host.step(id, false));
        }

        #[unsafe(method(accessibilityElementDidBecomeFocused))]
        fn became_focused(&self) {
            let id = self.ivars().0;
            tell(move |host| host.reach(id));
        }
    }
);

impl AccessElement {
    fn new(container: &Surface, id: u64) -> Option<Retained<Self>> {
        let this = Self::alloc(MainThreadMarker::from(container)).set_ivars((id, Cell::default()));
        // SAFETY: `initWithAccessibilityContainer:` is the designated initializer of
        // `UIAccessibilityElement`.
        unsafe { msg_send![super(this), initWithAccessibilityContainer: container] }
    }

    /// Has the element say what `item` does, at its place in what is read.
    fn stand_for(&self, item: &AccessItem, at: usize) {
        self.ivars().1.set(at);
        let [x, y, width, height] = item.frame.map(CGFloat::from);
        let frame = CGRect {
            origin: CGPoint { x, y },
            size: CGSize { width, height },
        };
        // SAFETY: the setters of `UIAccessibilityElement` take a string, a string, the traits
        // bitmask and a rectangle in the container's coordinates.
        unsafe {
            let _: () = msg_send![self, setAccessibilityLabel: &*NSString::from_str(&item.label)];
            let _: () = msg_send![self, setAccessibilityValue: &*NSString::from_str(&item.value)];
            let _: () = msg_send![self, setAccessibilityTraits: item.traits];
            let _: () = msg_send![self, setAccessibilityFrameInContainerSpace: frame];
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
    // SAFETY: UIKit's protocol of this name inherits from `UIScrollViewDelegate`, all optional.
    unsafe trait UITextViewDelegate: NSObjectProtocol + MainThreadOnly {}
);

extern_protocol!(
    #[allow(clippy::missing_safety_doc)]
    // SAFETY: UIKit's protocol of this name inherits from `NSObject`.
    unsafe trait UIEditMenuInteractionDelegate: NSObjectProtocol + MainThreadOnly {}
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

        #[unsafe(method(isAccessibilityElement))]
        fn is_accessibility_element(&self) -> bool {
            false
        }

        #[unsafe(method_id(accessibilityElements))]
        fn accessibility_elements(&self) -> Retained<NSArray<AccessElement>> {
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
struct SurfaceState {
    geometry: Cell<Option<Geometry>>,
    keyboard: Cell<CGFloat>,
    probe: RefCell<Option<Retained<AnyObject>>>,
    until: Cell<f64>,
    fingers: RefCell<Vec<usize>>,
}

impl Surface {
    /// The elements VoiceOver reads, made from what the host exposes and kept until it changes.
    fn build_access(&self) -> Retained<NSArray<AccessElement>> {
        let mut items = Vec::new();
        with_host(|host| items = host.access());
        let mut before = ACCESS.take().elements;
        let mut known = Known::default();
        let mut order = Vec::with_capacity(items.len());
        for (at, item) in items.iter().enumerate() {
            let what = (item.id, item.row);
            let element = before.remove(&what);
            if let Some(element) = element.or_else(|| AccessElement::new(self, item.id)) {
                element.stand_for(item, at);
                known.elements.insert(what, element.clone());
                order.push(element);
            }
        }
        let order = NSArray::from_retained_slice(&order);
        known.order = Some(order.clone());
        ACCESS.set(known);
        order
    }

    /// Adds a view that UIKit keeps under the keyboard's top, sliding with the keyboard.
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

    fn safe_area(&self) -> EdgeInsets {
        // SAFETY: `UIView` has `safeAreaInsets`.
        unsafe { msg_send![self, safeAreaInsets] }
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

    fn follow(&self) {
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

    fn touch(&self, phase: TouchPhase, touches: &AnyObject) {
        // SAFETY: `touches` is the `NSSet` of `UITouch` that UIKit passes to these methods, and
        // `allObjects` the array of them.
        let touches: Retained<NSArray<AnyObject>> = unsafe { msg_send![touches, allObjects] };
        for touch in &touches {
            // SAFETY: `UITouch` has `locationInView:`, which takes a view and returns a point.
            let point: CGPoint = unsafe { msg_send![&*touch, locationInView: self] };
            let finger = self.number_of(&touch, phase);
            with_host(|host| host.touch(phase, finger, point.x as f32, point.y as f32));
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

/// An activity that holds `saved` for the system to keep.
fn state_activity(saved: &[u8]) -> Retained<AnyObject> {
    let key = NSString::from_str(KEPT_IN);
    // SAFETY: `NSData`, `NSDictionary` and `NSUserActivity` have these class methods and
    // initializers; the bytes are copied by `dataWithBytes:length:` before the call returns.
    unsafe {
        let data: Retained<AnyObject> =
            msg_send![class!(NSData), dataWithBytes: saved.as_ptr(), length: saved.len()];
        let information: Retained<AnyObject> =
            msg_send![class!(NSDictionary), dictionaryWithObject: &*data, forKey: &*key];
        let activity: Allocated<AnyObject> = msg_send![class!(NSUserActivity), alloc];
        let activity: Retained<AnyObject> = msg_send![activity, initWithActivityType: &*key];
        let _: () = msg_send![&*activity, setUserInfo: &*information];
        activity
    }
}

/// What the system kept for a scene session that comes back, if anything.
fn kept_state(session: &AnyObject) -> Option<Vec<u8>> {
    let key = NSString::from_str(KEPT_IN);
    // SAFETY: a `UISceneSession` has a `stateRestorationActivity`, an `NSUserActivity` has a
    // `userInfo` dictionary, and the object kept under the key is the `NSData` put there; its
    // bytes are copied while it is alive.
    unsafe {
        let activity: Option<Retained<AnyObject>> = msg_send![session, stateRestorationActivity];
        let information: Option<Retained<AnyObject>> = msg_send![&*activity?, userInfo];
        let data: Option<Retained<AnyObject>> = msg_send![&*information?, objectForKey: &*key];
        let data = data?;
        let length: usize = msg_send![&*data, length];
        let bytes: *const u8 = msg_send![&*data, bytes];
        Some(match bytes.is_null() {
            true => Vec::new(),
            false => std::slice::from_raw_parts(bytes, length).to_vec(),
        })
    }
}

/// The links in a set of `UIOpenURLContext`s, or of `NSUserActivity`s that are of web pages.
fn links_in(set: Option<&AnyObject>, are_activities: bool) -> Vec<String> {
    let Some(set) = set else {
        return Vec::new();
    };
    // SAFETY: the set is an `NSSet`, whose `allObjects` is an array of its members; the URL is in
    // the property of each kind of member that is named here, and may be missing in an activity.
    unsafe {
        let members: Retained<NSArray<AnyObject>> = msg_send![set, allObjects];
        let link = |member: Retained<AnyObject>| {
            let url: Option<Retained<AnyObject>> = match are_activities {
                true => msg_send![&*member, webpageURL],
                false => msg_send![&*member, URL],
            };
            let text: Option<Retained<NSString>> = msg_send![&*url?, absoluteString];
            text.map(|text| text.to_string())
        };
        members.iter().filter_map(link).collect()
    }
}

/// Calls the host now, or soon when a call of the host itself is what led here.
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
        fn will_connect(&self, scene: &AnyObject, session: &AnyObject, options: &AnyObject) {
            let mtm = MainThreadMarker::from(self);
            if let Some(saved) = kept_state(session) {
                with_host(|host| host.restore(&saved));
            }
            // SAFETY: `options` is a `UISceneConnectionOptions`, which has these sets.
            let (contexts, activities): (Option<Retained<AnyObject>>, Option<Retained<AnyObject>>) =
                unsafe { (msg_send![options, URLContexts], msg_send![options, userActivities]) };
            let mut links = links_in(contexts.as_deref(), false);
            links.extend(links_in(activities.as_deref(), true));
            for link in links {
                with_host(|host| host.opened(&link));
            }
            // SAFETY: UIKit connects a `UIWindowScene` here, which is what
            // `initWithWindowScene:` takes; the other calls are plain UIKit setters and
            // getters with these signatures, on objects created just above.
            unsafe {
                let window: Allocated<AnyObject> = msg_send![class!(UIWindow), alloc];
                let window: Retained<AnyObject> = msg_send![window, initWithWindowScene: scene];
                let mut has_dark = false;
                with_host(|host| has_dark = host.has_dark());
                if !has_dark {
                    let _: () = msg_send![&*window, setOverrideUserInterfaceStyle: LIGHT];
                }
                let bounds: CGRect = msg_send![&*window, bounds];
                let view: Option<Retained<Surface>> =
                    msg_send![Surface::alloc(mtm), initWithFrame: bounds];
                VIEW.set(view.clone());
                if let Some(view) = &view {
                    let _: () = msg_send![&**view, setMultipleTouchEnabled: true];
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

    impl SceneDelegate {
        #[unsafe(method(sceneDidBecomeActive:))]
        fn became_active(&self, _scene: &AnyObject) {
            tell(|host| host.stands(Standing::Active));
        }

        #[unsafe(method(sceneWillResignActive:))]
        fn resigns(&self, _scene: &AnyObject) {
            tell(|host| host.stands(Standing::Inactive));
        }

        #[unsafe(method(sceneDidEnterBackground:))]
        fn went_away(&self, _scene: &AnyObject) {
            tell(|host| host.stands(Standing::Hidden));
        }

        #[unsafe(method(sceneWillEnterForeground:))]
        fn comes_back(&self, _scene: &AnyObject) {
            tell(|host| host.stands(Standing::Inactive));
        }

        #[unsafe(method(scene:openURLContexts:))]
        fn opens(&self, _scene: &AnyObject, contexts: &AnyObject) {
            for link in links_in(Some(contexts), false) {
                tell(move |host| host.opened(&link));
            }
        }

        #[unsafe(method(scene:continueUserActivity:))]
        fn goes_on(&self, _scene: &AnyObject, activity: &AnyObject) {
            // SAFETY: a set of one object, which is what `links_in` takes.
            let one: Option<Retained<AnyObject>> =
                unsafe { msg_send![class!(NSSet), setWithObject: activity] };
            for link in links_in(one.as_deref(), true) {
                tell(move |host| host.opened(&link));
            }
        }

        #[unsafe(method_id(stateRestorationActivityForScene:))]
        fn kept_activity(&self, _scene: &AnyObject) -> Option<Retained<AnyObject>> {
            let mut saved = Vec::new();
            if HOST.with(|host| host.try_borrow_mut().is_ok()) {
                with_host(|host| saved = host.save());
            }
            (!saved.is_empty()).then(|| state_activity(&saved))
        }
    }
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

        #[unsafe(method(applicationDidReceiveMemoryWarning:))]
        fn short_of_memory(&self, _app: &AnyObject) {
            tell(|host| host.short_of_memory());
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
