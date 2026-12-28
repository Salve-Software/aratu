//! The accessibility elements of the window.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityAnnouncementKey,
    NSAccessibilityAnnouncementRequestedNotification, NSAccessibilityButtonRole,
    NSAccessibilityCheckBoxRole, NSAccessibilityCustomAction, NSAccessibilityElement,
    NSAccessibilityGroupRole, NSAccessibilityImageRole, NSAccessibilityLayoutChangedNotification,
    NSAccessibilityLinkRole, NSAccessibilityPostNotification,
    NSAccessibilityPostNotificationWithUserInfo, NSAccessibilityPriorityKey,
    NSAccessibilityPriorityLevel, NSAccessibilityRadioButtonRole, NSAccessibilityRole,
    NSAccessibilitySecureTextFieldSubrole, NSAccessibilitySliderRole,
    NSAccessibilityStaticTextRole, NSAccessibilitySubrole, NSAccessibilityTabButtonSubrole,
    NSAccessibilityTextAreaRole, NSAccessibilityTextFieldRole, NSApplication, NSView,
};
use objc2_foundation::{
    NSArray, NSDictionary, NSNumber, NSPoint, NSRect, NSSize, NSString, ns_string,
};

use super::{AratuView, VIEW};
use crate::host::{AccessItem, AccessRole, FieldAccess, after_host, ask_host, with_host};

#[derive(Default)]
struct ElementCache {
    elements: HashMap<(u64, u64), Retained<Element>>,
    order: Option<Retained<NSArray<AnyObject>>>,
    was_requested: bool,
}

thread_local! {
    static CACHE: RefCell<ElementCache> = RefCell::default();
}

/// Discards the cached elements.
pub fn access_changed() {
    CACHE.with_borrow_mut(|known| known.order = None);
}

/// Returns whether an assistive technology has asked for the elements.
pub fn is_screen_reader_on() -> bool {
    CACHE.with_borrow(|known| known.was_requested)
}

/// Announces that a new screen is shown.
pub fn announce_screen() {
    announce_changes();
}

/// Announces that the elements changed.
pub fn announce_changes() {
    after_host(|| {
        if let Some(view) = VIEW.with_borrow(Clone::clone) {
            // SAFETY: the view is an element of the window, and the name is AppKit's constant.
            unsafe {
                NSAccessibilityPostNotification(&view, NSAccessibilityLayoutChangedNotification);
            }
        }
    });
}

/// Has VoiceOver say a text.
pub fn announce(text: &str) {
    let text = NSString::from_str(text);
    let priority = NSNumber::new_isize(NSAccessibilityPriorityLevel::Medium.0);
    after_host(move || {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let app = NSApplication::sharedApplication(mtm);
        // SAFETY: the names are AppKit's constants, and the values are what each of them takes.
        unsafe {
            let names = [NSAccessibilityAnnouncementKey, NSAccessibilityPriorityKey];
            let values: [&AnyObject; 2] = [&text, &priority];
            NSAccessibilityPostNotificationWithUserInfo(
                &app,
                NSAccessibilityAnnouncementRequestedNotification,
                Some(&NSDictionary::from_slices(&names, &values)),
            );
        }
    });
}

fn role(kind: AccessRole) -> &'static NSAccessibilityRole {
    // SAFETY: AppKit's constants, there for as long as the process runs.
    unsafe {
        match kind {
            AccessRole::Button => NSAccessibilityButtonRole,
            AccessRole::Link => NSAccessibilityLinkRole,
            AccessRole::Tab => NSAccessibilityRadioButtonRole,
            AccessRole::Text => NSAccessibilityStaticTextRole,
            AccessRole::Header => ns_string!("AXHeading"),
            AccessRole::Image => NSAccessibilityImageRole,
            AccessRole::Field(field) if field.is_multiline => NSAccessibilityTextAreaRole,
            AccessRole::Field(_) => NSAccessibilityTextFieldRole,
            AccessRole::Toggle => NSAccessibilityCheckBoxRole,
            AccessRole::Slider => NSAccessibilitySliderRole,
            AccessRole::TabBar | AccessRole::Scroll(_) | AccessRole::NativeView(_) => {
                NSAccessibilityGroupRole
            }
        }
    }
}

fn subrole(kind: AccessRole) -> Option<&'static NSAccessibilitySubrole> {
    // SAFETY: AppKit's constants, there for as long as the process runs.
    unsafe {
        match kind {
            AccessRole::Tab => Some(NSAccessibilityTabButtonSubrole),
            AccessRole::Field(field) if field.is_secure => {
                Some(NSAccessibilitySecureTextFieldSubrole)
            }
            _ => None,
        }
    }
}

pub(super) struct ElementState {
    id: u64,
    rect: Cell<NSRect>,
    view: Weak<AratuView>,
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
            self.screen_frame()
        }

        #[unsafe(method_id(accessibilityParent))]
        fn parent(&self) -> Option<Retained<AratuView>> {
            self.ivars().view.load()
        }

        #[unsafe(method(accessibilityPerformPress))]
        fn press(&self) -> bool {
            let mut done = false;
            with_host(|host| done = host.access_activated(self.ivars().id));
            done
        }

        #[unsafe(method(accessibilityPerformIncrement))]
        fn increment(&self) -> bool {
            with_host(|host| host.access_adjusted(self.ivars().id, true));
            true
        }

        #[unsafe(method(accessibilityPerformDecrement))]
        fn decrement(&self) -> bool {
            with_host(|host| host.access_adjusted(self.ivars().id, false));
            true
        }
    }
);

impl Element {
    fn new(view: &AratuView, id: u64) -> Retained<Self> {
        let this = Self::alloc(MainThreadMarker::from(view)).set_ivars(ElementState {
            id,
            rect: Cell::default(),
            view: Weak::new(view),
        });
        // SAFETY: `init` is the designated initializer of `NSAccessibilityElement`.
        unsafe { msg_send![super(this), init] }
    }

    fn screen_frame(&self) -> NSRect {
        let rect = self.ivars().rect.get();
        let view = self.ivars().view.load();
        view.map_or(rect, |view| view.to_screen(rect))
    }

    fn update(&self, item: &AccessItem) {
        let [x, y, width, height] = item.frame.map(f64::from);
        let rect = NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
        self.ivars().rect.set(rect);
        let value: Retained<AnyObject> = match item.checked {
            Some(on) => NSNumber::new_i32(i32::from(on)).into(),
            None => NSString::from_str(&item.value).into(),
        };
        let field = match item.role {
            AccessRole::Field(field) => field,
            _ => FieldAccess::default(),
        };
        self.setAccessibilityRole(Some(role(item.role)));
        self.setAccessibilitySubrole(subrole(item.role));
        self.setAccessibilityFocused(field.is_edited);
        self.setAccessibilityLabel(Some(&NSString::from_str(&item.label)));
        // SAFETY: a value is a string, or a number for what is on or off.
        unsafe { self.setAccessibilityValue(Some(&value)) };
        self.setAccessibilityEnabled(item.enabled);
        self.setAccessibilitySelected(item.selected);
        self.setAccessibilityCustomActions(Some(&actions_of(item)));
    }
}

fn actions_of(item: &AccessItem) -> Retained<NSArray<NSAccessibilityCustomAction>> {
    let actions = item.actions.iter().enumerate();
    let actions = actions.map(|(index, name)| {
        let id = item.id;
        let handler = RcBlock::new(move || {
            with_host(|host| host.access_performed(id, index));
            Bool::YES
        });
        NSAccessibilityCustomAction::initWithName_handler(
            NSAccessibilityCustomAction::alloc(),
            &NSString::from_str(name),
            Some(&handler),
        )
    });
    NSArray::from_retained_slice(&actions.collect::<Vec<_>>())
}

pub(super) fn elements(view: &AratuView) -> Retained<NSArray<AnyObject>> {
    if let Some(order) = CACHE.with_borrow(|known| known.order.clone()) {
        return order;
    }
    let Some(mut items) = ask_host(|host| host.access_items()) else {
        return NSArray::new();
    };
    items.retain(|item| !matches!(item.role, AccessRole::Scroll(_) | AccessRole::TabBar));
    let mut before = CACHE.take().elements;
    let mut known = ElementCache {
        was_requested: true,
        ..ElementCache::default()
    };
    let mut order: Vec<Retained<AnyObject>> = Vec::with_capacity(items.len());
    for item in &items {
        if let AccessRole::NativeView(number) = item.role {
            let mounted = ask_host(|host| host.native_view(number)).flatten();
            order.extend(mounted.map(|mounted| mounted.view().retain().into()));
            continue;
        }
        let what = (item.id, item.row);
        let element = before.remove(&what);
        let element = element.unwrap_or_else(|| Element::new(view, item.id));
        element.update(item);
        known.elements.insert(what, element.clone());
        order.push(element.into());
    }
    let order = NSArray::from_retained_slice(&order);
    known.order = Some(order.clone());
    CACHE.set(known);
    order
}

pub(super) fn element_at(view: &AratuView, point: NSPoint) -> Retained<AnyObject> {
    let holds = |rect: NSRect| {
        let (from, to) = (rect.origin, rect.max());
        (from.x..to.x).contains(&point.x) && (from.y..to.y).contains(&point.y)
    };
    let place = |one: &AnyObject| match one.downcast_ref::<Element>() {
        Some(element) => element.screen_frame(),
        None => one.downcast_ref::<NSView>().map_or(NSRect::ZERO, |native| {
            view.to_screen(view.convertRect_fromView(native.bounds(), Some(native)))
        }),
    };
    let elements = elements(view).to_vec();
    let hit = elements.into_iter().rev().find(|one| holds(place(one)));
    let Some(hit) = hit else {
        return view.retain().into();
    };
    let inside = hit.downcast_ref::<NSView>().and_then(|native| {
        // SAFETY: `NSView` has it, with a point of the screen.
        let inside: Option<Retained<AnyObject>> =
            unsafe { msg_send![native, accessibilityHitTest: point] };
        inside
    });
    inside.unwrap_or(hit)
}
