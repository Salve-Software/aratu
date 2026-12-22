//! The accessibility elements of the view, for VoiceOver.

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

use super::view::AratuView;
use crate::host::{AccessItem, AccessRole, ask_host, notify_host, with_host};

// `RTLD_DEFAULT` on Apple systems.
const RTLD_DEFAULT: *mut c_void = -2_isize as *mut c_void;

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

// Available from iOS 17, so it is looked up at run time.
fn toggle_trait() -> u64 {
    static TRAIT: OnceLock<u64> = OnceLock::new();
    *TRAIT.get_or_init(|| {
        // SAFETY: the name is a string that ends, and looking it up changes nothing.
        let found = unsafe { dlsym(RTLD_DEFAULT, c"UIAccessibilityTraitToggleButton".as_ptr()) };
        match found.is_null() {
            true => 0,
            // SAFETY: UIKit's symbol of this name is a `UIAccessibilityTraits`, a 64-bit integer.
            false => unsafe { found.cast::<u64>().read() },
        }
    })
}

fn traits_of(item: &AccessItem) -> u64 {
    const BUTTON: u64 = 1;
    const IMAGE: u64 = 1 << 2;
    const PICKED: u64 = 1 << 3;
    const TEXT: u64 = 1 << 6;
    const OFF: u64 = 1 << 8;
    const STEPS: u64 = 1 << 12;
    const HEADER: u64 = 1 << 16;
    let kind = match item.role {
        AccessRole::Button => BUTTON,
        AccessRole::Text => TEXT,
        AccessRole::Header => HEADER,
        AccessRole::Image => IMAGE,
        AccessRole::Field => 0,
        AccessRole::Toggle => BUTTON | toggle_trait(),
        AccessRole::Slider => STEPS,
        AccessRole::NativeView(_) => 0,
    };
    let off = if item.enabled { 0 } else { OFF };
    kind | off | if item.selected { PICKED } else { 0 }
}

#[derive(Default)]
pub(super) struct ElementCache {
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

/// Discards the cached elements.
pub fn access_changed() {
    CACHE.with_borrow_mut(|known| known.order = None);
}

/// Returns whether VoiceOver is running.
pub fn is_screen_reader_on() -> bool {
    // SAFETY: a plain UIKit function callable on the main thread.
    unsafe { UIAccessibilityIsVoiceOverRunning() }
}

/// Announces that a new screen is shown; VoiceOver goes to its first element.
pub fn announce_screen() {
    // SAFETY: a UIKit function called on the main thread; no argument means the first element.
    unsafe { UIAccessibilityPostNotification(UIAccessibilityScreenChangedNotification, None) }
}

/// Announces that the elements changed.
pub fn announce_changes() {
    // SAFETY: a UIKit function called on the main thread; the argument is optional.
    unsafe { UIAccessibilityPostNotification(UIAccessibilityLayoutChangedNotification, None) }
}

thread_local! {
    pub(super) static CACHE: RefCell<ElementCache> = RefCell::default();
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
            with_host(|host| done = host.access_activated(self.ivars().0));
            done
        }

        #[unsafe(method(accessibilityScroll:))]
        fn scroll(&self, direction: isize) -> bool {
            let mut done = false;
            with_host(|host| done = host.access_scrolled(self.ivars().1.get(), direction));
            done
        }

        #[unsafe(method(accessibilityIncrement))]
        fn increment(&self) {
            let id = self.ivars().0;
            with_host(|host| host.access_adjusted(id, true));
        }

        #[unsafe(method(accessibilityDecrement))]
        fn decrement(&self) {
            let id = self.ivars().0;
            with_host(|host| host.access_adjusted(id, false));
        }

        #[unsafe(method(accessibilityElementDidBecomeFocused))]
        fn became_focused(&self) {
            let id = self.ivars().0;
            notify_host(move |host| host.access_focused(id));
        }
    }
);

impl AccessElement {
    fn new(container: &AratuView, id: u64) -> Option<Retained<Self>> {
        let this = Self::alloc(MainThreadMarker::from(container)).set_ivars((id, Cell::default()));
        // SAFETY: this is the designated initializer of `UIAccessibilityElement`.
        unsafe { msg_send![super(this), initWithAccessibilityContainer: container] }
    }

    fn update(&self, item: &AccessItem, at: usize) {
        self.ivars().1.set(at);
        let [x, y, width, height] = item.frame.map(CGFloat::from);
        let frame = CGRect {
            origin: CGPoint { x, y },
            size: CGSize { width, height },
        };
        let value = match item.checked {
            Some(true) => "1",
            Some(false) => "0",
            None => &item.value,
        };
        // SAFETY: `UIAccessibilityElement` has these setters, with these types.
        unsafe {
            let _: () = msg_send![self, setAccessibilityLabel: &*NSString::from_str(&item.label)];
            let _: () = msg_send![self, setAccessibilityValue: &*NSString::from_str(value)];
            let _: () = msg_send![self, setAccessibilityTraits: traits_of(item)];
            let _: () = msg_send![self, setAccessibilityFrameInContainerSpace: frame];
        }
    }
}

impl AratuView {
    pub(super) fn build_elements(&self) -> Retained<NSArray<AnyObject>> {
        let mut items = Vec::new();
        with_host(|host| items = host.access_items());
        let mut before = CACHE.take().elements;
        let mut known = ElementCache::default();
        let mut order: Vec<Retained<AnyObject>> = Vec::with_capacity(items.len());
        for (at, item) in items.iter().enumerate() {
            if let AccessRole::NativeView(number) = item.role {
                let mounted = ask_host(|host| host.native_view(number)).flatten();
                order.extend(mounted.map(|mounted| mounted.view().retain().into()));
                continue;
            }
            let what = (item.id, item.row);
            let element = before.remove(&what);
            if let Some(element) = element.or_else(|| AccessElement::new(self, item.id)) {
                element.update(item, at);
                known.elements.insert(what, element.clone());
                order.push(element.into());
            }
        }
        let order = NSArray::from_retained_slice(&order);
        known.order = Some(order.clone());
        CACHE.set(known);
        order
    }
}
