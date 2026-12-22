//! What VoiceOver reads: an element of the system's for each the host exposes.

use objc2::DefinedClass;
use objc2::Message;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::sync::OnceLock;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, extern_class, msg_send};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSString};

use super::surface::Surface;
use crate::host::{AccessItem, Kind, ask, tell, with_host};

/// `RTLD_DEFAULT` on Apple systems: look in every image loaded.
const EVERYWHERE: *mut c_void = -2_isize as *mut c_void;

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

/// `UIAccessibilityTraitToggleButton`, which VoiceOver reads as a switch, from iOS 17; none before.
fn toggle_trait() -> u64 {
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

/// The `UIAccessibilityTraits` of what an element is.
fn traits_of(item: &AccessItem) -> u64 {
    const BUTTON: u64 = 1;
    const IMAGE: u64 = 1 << 2;
    const PICKED: u64 = 1 << 3;
    const TEXT: u64 = 1 << 6;
    const OFF: u64 = 1 << 8;
    const STEPS: u64 = 1 << 12;
    const HEADER: u64 = 1 << 16;
    let kind = match item.kind {
        Kind::Button => BUTTON,
        Kind::Text => TEXT,
        Kind::Header => HEADER,
        Kind::Image => IMAGE,
        Kind::Field => 0,
        Kind::Toggle => BUTTON | toggle_trait(),
        Kind::Slider => STEPS,
        Kind::Guest(_) => 0,
    };
    let off = if item.enabled { 0 } else { OFF };
    kind | off | if item.picked { PICKED } else { 0 }
}

/// The elements VoiceOver was given, kept by what they stand for, and in order until that changes.
#[derive(Default)]
pub(super) struct Known {
    elements: HashMap<(u64, u64), Retained<AccessElement>>,
    pub(super) order: Option<Retained<NSArray<AnyObject>>>,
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

thread_local! {
    pub(super) static ACCESS: RefCell<Known> = RefCell::default();
}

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
        let value = match item.on {
            Some(true) => "1",
            Some(false) => "0",
            None => &item.value,
        };
        // SAFETY: the setters of `UIAccessibilityElement` take a string, a string, the traits
        // bitmask and a rectangle in the container's coordinates.
        unsafe {
            let _: () = msg_send![self, setAccessibilityLabel: &*NSString::from_str(&item.label)];
            let _: () = msg_send![self, setAccessibilityValue: &*NSString::from_str(value)];
            let _: () = msg_send![self, setAccessibilityTraits: traits_of(item)];
            let _: () = msg_send![self, setAccessibilityFrameInContainerSpace: frame];
        }
    }
}

impl Surface {
    /// The elements VoiceOver reads, made from what the host exposes and kept until it changes.
    pub(super) fn build_access(&self) -> Retained<NSArray<AnyObject>> {
        let mut items = Vec::new();
        with_host(|host| items = host.access());
        let mut before = ACCESS.take().elements;
        let mut known = Known::default();
        let mut order: Vec<Retained<AnyObject>> = Vec::with_capacity(items.len());
        for (at, item) in items.iter().enumerate() {
            if let Kind::Guest(number) = item.kind {
                let guest = ask(|host| host.guest(number)).flatten();
                order.extend(guest.map(|guest| guest.view().retain().into()));
                continue;
            }
            let what = (item.id, item.row);
            let element = before.remove(&what);
            if let Some(element) = element.or_else(|| AccessElement::new(self, item.id)) {
                element.stand_for(item, at);
                known.elements.insert(what, element.clone());
                order.push(element.into());
            }
        }
        let order = NSArray::from_retained_slice(&order);
        known.order = Some(order.clone());
        ACCESS.set(known);
        order
    }
}
