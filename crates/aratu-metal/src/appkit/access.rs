//! What a reader such as VoiceOver is told of the window: an element for each thing shown.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityButtonRole, NSAccessibilityCheckBoxRole,
    NSAccessibilityElement, NSAccessibilityGroupRole, NSAccessibilityImageRole,
    NSAccessibilityLayoutChangedNotification, NSAccessibilityPostNotification, NSAccessibilityRole,
    NSAccessibilitySliderRole, NSAccessibilityStaticTextRole, NSAccessibilityTextFieldRole, NSView,
};
use objc2_foundation::{NSArray, NSNumber, NSPoint, NSRect, NSSize, NSString, ns_string};

use super::{Surface, VIEW};
use crate::host::{AccessItem, Kind, after_host, ask, with_host};

/// The elements a reader was given, by what they stand for, and in order until that changes.
#[derive(Default)]
struct Known {
    elements: HashMap<(u64, u64), Retained<Element>>,
    order: Option<Retained<NSArray<AnyObject>>>,
    asked: bool,
}

thread_local! {
    static KNOWN: RefCell<Known> = RefCell::default();
}

/// What is read changed: who asks for the elements next gets them as they are then.
pub fn access_changed() {
    KNOWN.with_borrow_mut(|known| known.order = None);
}

/// Whether a reader ever asked what is shown.
pub fn is_read_aloud() -> bool {
    KNOWN.with_borrow(|known| known.asked)
}

/// Tells readers that another screen came in.
pub fn screen_changed() {
    read_again();
}

/// Tells readers to ask for the elements again.
pub fn read_again() {
    after_host(|| {
        if let Some(view) = VIEW.with_borrow(Clone::clone) {
            // SAFETY: the view is an element of the window, and the name is AppKit's constant.
            unsafe {
                NSAccessibilityPostNotification(&view, NSAccessibilityLayoutChangedNotification);
            }
        }
    });
}

fn role(kind: Kind) -> &'static NSAccessibilityRole {
    // SAFETY: AppKit's constants, there for as long as the process runs.
    unsafe {
        match kind {
            Kind::Button => NSAccessibilityButtonRole,
            Kind::Text => NSAccessibilityStaticTextRole,
            Kind::Header => ns_string!("AXHeading"),
            Kind::Image => NSAccessibilityImageRole,
            Kind::Field => NSAccessibilityTextFieldRole,
            Kind::Toggle => NSAccessibilityCheckBoxRole,
            Kind::Slider => NSAccessibilitySliderRole,
            Kind::Guest(_) => NSAccessibilityGroupRole,
        }
    }
}

pub(super) struct ElementState {
    id: u64,
    rect: Cell<NSRect>,
    view: Weak<Surface>,
}

define_class!(
    // SAFETY: `NSAccessibilityElement` may be subclassed, and `Element` has no `Drop`.
    #[unsafe(super(NSAccessibilityElement, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuAccessElement"]
    #[ivars = ElementState]
    pub(super) struct Element;

    unsafe impl NSObjectProtocol for Element {}

    impl Element {
        #[unsafe(method(accessibilityFrame))]
        fn frame(&self) -> NSRect {
            self.on_screen()
        }

        #[unsafe(method_id(accessibilityParent))]
        fn parent(&self) -> Option<Retained<Surface>> {
            self.ivars().view.load()
        }

        #[unsafe(method(accessibilityPerformPress))]
        fn press(&self) -> bool {
            let mut done = false;
            with_host(|host| done = host.activate(self.ivars().id));
            done
        }

        #[unsafe(method(accessibilityPerformIncrement))]
        fn increment(&self) -> bool {
            with_host(|host| host.step(self.ivars().id, true));
            true
        }

        #[unsafe(method(accessibilityPerformDecrement))]
        fn decrement(&self) -> bool {
            with_host(|host| host.step(self.ivars().id, false));
            true
        }
    }
);

impl Element {
    fn new(view: &Surface, id: u64) -> Retained<Self> {
        let this = Self::alloc(MainThreadMarker::from(view)).set_ivars(ElementState {
            id,
            rect: Cell::default(),
            view: Weak::new(view),
        });
        // SAFETY: `init` is the designated initializer of `NSAccessibilityElement`.
        unsafe { msg_send![super(this), init] }
    }

    fn on_screen(&self) -> NSRect {
        let rect = self.ivars().rect.get();
        let view = self.ivars().view.load();
        view.map_or(rect, |view| view.to_screen(rect))
    }

    /// Has the element say what `item` is.
    fn stand_for(&self, item: &AccessItem) {
        let [x, y, width, height] = item.frame.map(f64::from);
        let rect = NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
        self.ivars().rect.set(rect);
        let value: Retained<AnyObject> = match item.on {
            Some(on) => NSNumber::new_i32(i32::from(on)).into(),
            None => NSString::from_str(&item.value).into(),
        };
        self.setAccessibilityRole(Some(role(item.kind)));
        self.setAccessibilityLabel(Some(&NSString::from_str(&item.label)));
        // SAFETY: a value is a string, or a number for what is on or off.
        unsafe { self.setAccessibilityValue(Some(&value)) };
        self.setAccessibilityEnabled(item.enabled);
        self.setAccessibilitySelected(item.picked);
    }
}

/// The elements of the window, made from what the host exposes and kept until it changes.
pub(super) fn elements(view: &Surface) -> Retained<NSArray<AnyObject>> {
    if let Some(order) = KNOWN.with_borrow(|known| known.order.clone()) {
        return order;
    }
    let mut items = Vec::new();
    with_host(|host| items = host.access());
    let mut before = KNOWN.take().elements;
    let mut known = Known {
        asked: true,
        ..Known::default()
    };
    let mut order: Vec<Retained<AnyObject>> = Vec::with_capacity(items.len());
    for item in &items {
        if let Kind::Guest(number) = item.kind {
            let guest = ask(|host| host.guest(number)).flatten();
            order.extend(guest.map(|guest| guest.view().retain().into()));
            continue;
        }
        let what = (item.id, item.row);
        let element = before.remove(&what);
        let element = element.unwrap_or_else(|| Element::new(view, item.id));
        element.stand_for(item);
        known.elements.insert(what, element.clone());
        order.push(element.into());
    }
    let order = NSArray::from_retained_slice(&order);
    known.order = Some(order.clone());
    KNOWN.set(known);
    order
}

/// The topmost element at a point of the screen, or the view itself where there is none.
pub(super) fn element_at(view: &Surface, point: NSPoint) -> Retained<AnyObject> {
    let holds = |rect: NSRect| {
        let (from, to) = (rect.origin, rect.max());
        (from.x..to.x).contains(&point.x) && (from.y..to.y).contains(&point.y)
    };
    let place = |one: &AnyObject| match one.downcast_ref::<Element>() {
        Some(element) => element.on_screen(),
        None => one.downcast_ref::<NSView>().map_or(NSRect::ZERO, |guest| {
            view.to_screen(view.convertRect_fromView(guest.bounds(), Some(guest)))
        }),
    };
    let elements = elements(view).to_vec();
    let hit = elements.into_iter().rev().find(|one| holds(place(one)));
    let Some(hit) = hit else {
        return view.retain().into();
    };
    let inside = hit.downcast_ref::<NSView>().and_then(|guest| {
        // SAFETY: `NSView` has it, with a point of the screen.
        let inside: Option<Retained<AnyObject>> =
            unsafe { msg_send![guest, accessibilityHitTest: point] };
        inside
    });
    inside.unwrap_or(hit)
}
