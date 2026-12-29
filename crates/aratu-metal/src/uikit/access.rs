//! The accessibility elements of the view, for VoiceOver.

use objc2::DefinedClass;
use objc2::Message;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::ptr::NonNull;
use std::sync::OnceLock;

use block2::RcBlock;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, extern_class, msg_send};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSAttributedString, NSDictionary, NSNumber, NSString};

use super::scroller::Scroller;
use super::view::AratuView;
use super::{VIEW, editor};
use crate::host::turns::AppId;
#[cfg(hosted)]
use crate::host::turns::Kept;
use crate::host::{
    AccessItem, AccessRole, FieldAccess, ScrollRange, ask_host, notify_host, with_host,
};

// `RTLD_DEFAULT` on Apple systems.
const RTLD_DEFAULT: *mut c_void = -2_isize as *mut c_void;

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

// Available from iOS 17, so it is looked up at run time.
fn toggle_trait() -> u64 {
    static TRAIT: OnceLock<u64> = OnceLock::new();
    *TRAIT.get_or_init(|| {
        // SAFETY: the name is a C string.
        let symbol = unsafe { dlsym(RTLD_DEFAULT, c"UIAccessibilityTraitToggleButton".as_ptr()) };
        if symbol.is_null() {
            return 0;
        }
        // SAFETY: in UIKit this symbol is a `UIAccessibilityTraits`, a 64-bit integer.
        unsafe { symbol.cast::<u64>().read() }
    })
}

fn traits_of(item: &AccessItem) -> u64 {
    const BUTTON: u64 = 1;
    const LINK: u64 = 1 << 1;
    const IMAGE: u64 = 1 << 2;
    const PICKED: u64 = 1 << 3;
    const TEXT: u64 = 1 << 6;
    const OFF: u64 = 1 << 8;
    const STEPS: u64 = 1 << 12;
    const TAB_BAR: u64 = 1 << 15;
    const HEADER: u64 = 1 << 16;
    let kind = match item.role {
        AccessRole::Button | AccessRole::Tab => BUTTON,
        AccessRole::Link => LINK,
        AccessRole::TabBar => TAB_BAR,
        AccessRole::Text => TEXT,
        AccessRole::Header => HEADER,
        AccessRole::Image => IMAGE,
        AccessRole::Toggle => BUTTON | toggle_trait(),
        AccessRole::Slider => STEPS,
        AccessRole::Field(_) | AccessRole::Scroll(_) | AccessRole::NativeView(_) => 0,
    };
    let off = if item.enabled { 0 } else { OFF };
    kind | off | if item.selected { PICKED } else { 0 }
}

#[derive(Default)]
struct ElementCache {
    elements: HashMap<(u64, u64), Retained<AccessElement>>,
    scrollers: HashMap<u64, Retained<Scroller>>,
    tab_bars: HashMap<u64, Retained<AccessibilityElement>>,
    order: Option<Retained<NSArray<AnyObject>>>,
}

#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {
    fn UIAccessibilityIsVoiceOverRunning() -> bool;
    fn UIAccessibilityPostNotification(notification: u32, argument: Option<&AnyObject>);
    fn UIAccessibilityConvertFrameToScreenCoordinates(rect: CGRect, view: &AratuView) -> CGRect;
    static UIAccessibilityLayoutChangedNotification: u32;
    static UIAccessibilityScreenChangedNotification: u32;
    static UIAccessibilityPageScrolledNotification: u32;
    static UIAccessibilityAnnouncementNotification: u32;
    static UIAccessibilitySpeechAttributeQueueAnnouncement: &'static NSString;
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
    #[cfg(not(hosted))]
    let shown_in = None;
    #[cfg(hosted)]
    let view = VIEW.with_borrow(Clone::clone);
    #[cfg(hosted)]
    let shown_in = view.as_deref().map(AsRef::as_ref);
    // SAFETY: a UIKit function called on the main thread; no argument means the first element.
    unsafe { UIAccessibilityPostNotification(UIAccessibilityScreenChangedNotification, shown_in) }
}

/// Announces that the elements changed.
pub fn announce_changes() {
    // SAFETY: a UIKit function called on the main thread; the argument is optional.
    unsafe { UIAccessibilityPostNotification(UIAccessibilityLayoutChangedNotification, None) }
}

/// Has VoiceOver say a text, once it is through with what it is saying.
pub fn announce(text: &str) {
    let text = NSString::from_str(text);
    let is_queued = NSNumber::new_bool(true);
    // SAFETY: a constant of UIKit, whose value is a number that says yes or no.
    let text = unsafe {
        let queued = UIAccessibilitySpeechAttributeQueueAnnouncement;
        let attributes = NSDictionary::<NSString, AnyObject>::from_slices(&[queued], &[&is_queued]);
        NSAttributedString::new_with_attributes(&text, &attributes)
    };
    // SAFETY: a UIKit function called on the main thread, and the argument is a text.
    unsafe {
        UIAccessibilityPostNotification(UIAccessibilityAnnouncementNotification, Some(&text));
    }
}

thread_local! {
    static CACHE: RefCell<ElementCache> = RefCell::default();
}

#[cfg(hosted)]
pub(super) fn keep_per_app(kept: &mut Kept) {
    kept.ref_cell(&CACHE, ElementCache::default());
}

pub(super) fn scroll_from(id: u64, direction: isize) -> bool {
    let mut done = false;
    with_host(|host| done = host.access_scrolled(id, direction));
    if done {
        // SAFETY: a UIKit function called on the main thread; the argument is optional.
        unsafe { UIAccessibilityPostNotification(UIAccessibilityPageScrolledNotification, None) }
    }
    done
}

#[derive(Default)]
struct ElementState {
    app: AppId,
    id: u64,
    frame: Cell<CGRect>,
    field: Cell<Option<FieldAccess>>,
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
    #[ivars = ElementState]
    struct AccessElement;

    impl AccessElement {
        #[unsafe(method(accessibilityActivate))]
        fn activate(&self) -> bool {
            let turn = self.ivars().app.begin_turn();
            turn.is_some_and(|_turn| {
                let mut done = false;
                with_host(|host| done = host.access_activated(self.ivars().id));
                done
            })
        }

        // The fields of UIKit know their traits only a while after a reader has first asked.
        #[unsafe(method(accessibilityTraits))]
        fn traits(&self) -> u64 {
            // SAFETY: this is the getter of the superclass.
            let own: u64 = unsafe { msg_send![super(self), accessibilityTraits] };
            let turn = self.ivars().app.begin_turn();
            let field = self.ivars().field.get().filter(|_| turn.is_some());
            own | field.map_or(0, editor::access_traits)
        }

        #[unsafe(method(accessibilityFrame))]
        fn screen_frame(&self) -> CGRect {
            let frame = self.ivars().frame.get();
            let _turn = self.ivars().app.begin_turn();
            let view = VIEW.with_borrow(Clone::clone);
            view.map_or(frame, |view| {
                // SAFETY: a UIKit function called on the main thread, with a view.
                unsafe { UIAccessibilityConvertFrameToScreenCoordinates(frame, &view) }
            })
        }

        #[unsafe(method(accessibilityScroll:))]
        fn scroll(&self, direction: isize) -> bool {
            let turn = self.ivars().app.begin_turn();
            turn.is_some_and(|_turn| scroll_from(self.ivars().id, direction))
        }

        #[unsafe(method(accessibilityIncrement))]
        fn increment(&self) {
            let Some(_turn) = self.ivars().app.begin_turn() else {
                return;
            };
            let id = self.ivars().id;
            with_host(|host| host.access_adjusted(id, true));
        }

        #[unsafe(method(accessibilityDecrement))]
        fn decrement(&self) {
            let Some(_turn) = self.ivars().app.begin_turn() else {
                return;
            };
            let id = self.ivars().id;
            with_host(|host| host.access_adjusted(id, false));
        }

        #[unsafe(method(accessibilityElementDidBecomeFocused))]
        fn became_focused(&self) {
            let Some(_turn) = self.ivars().app.begin_turn() else {
                return;
            };
            let id = self.ivars().id;
            notify_host(move |host| host.access_focused(id));
        }
    }
);

impl AccessElement {
    fn new(view: &AratuView, id: u64) -> Option<Retained<Self>> {
        let this = Self::alloc(MainThreadMarker::from(view)).set_ivars(ElementState {
            app: AppId::current(),
            id,
            ..ElementState::default()
        });
        // SAFETY: this is the designated initializer of `UIAccessibilityElement`.
        unsafe { msg_send![super(this), initWithAccessibilityContainer: view] }
    }

    fn update(&self, item: &AccessItem, container: &AnyObject) {
        self.ivars().field.set(match item.role {
            AccessRole::Field(field) => Some(field),
            _ => None,
        });
        let [x, y, width, height] = item.frame.map(CGFloat::from);
        self.ivars().frame.set(CGRect {
            origin: CGPoint { x, y },
            size: CGSize { width, height },
        });
        let value = match item.checked {
            Some(true) => "1",
            Some(false) => "0",
            None => &item.value,
        };
        // SAFETY: `UIAccessibilityElement` has these setters, with these types.
        unsafe {
            let _: () = msg_send![self, setAccessibilityContainer: container];
            let _: () = msg_send![self, setAccessibilityLabel: &*NSString::from_str(&item.label)];
            let _: () = msg_send![self, setAccessibilityValue: &*NSString::from_str(value)];
            let _: () = msg_send![self, setAccessibilityTraits: traits_of(item)];
            let _: () = msg_send![self, setAccessibilityCustomActions: &*actions_of(item)];
        }
    }
}

fn actions_of(item: &AccessItem) -> Retained<NSArray<AnyObject>> {
    let actions = item.actions.iter().enumerate();
    let actions = actions.filter_map(|(index, name)| {
        let (app, id) = (AppId::current(), item.id);
        let handler = RcBlock::new(move |_: NonNull<AnyObject>| {
            let Some(_turn) = app.begin_turn() else {
                return Bool::NO;
            };
            with_host(|host| host.access_performed(id, index));
            Bool::YES
        });
        let action = AnyClass::get(c"UIAccessibilityCustomAction")?;
        // SAFETY: the initializer takes a name and a block that gets the action and returns whether
        // it was done.
        unsafe {
            let action: Allocated<AnyObject> = msg_send![action, alloc];
            msg_send![action, initWithName: &*NSString::from_str(name), actionHandler: &*handler]
        }
    });
    NSArray::from_retained_slice(&actions.collect::<Vec<Retained<AnyObject>>>())
}

struct Builder<'a> {
    view: &'a AratuView,
    before: ElementCache,
    known: ElementCache,
    inside: HashMap<Option<usize>, Vec<Retained<AnyObject>>>,
    containers: HashMap<usize, Container>,
}

enum Container {
    Scroller(Retained<Scroller>),
    TabBar(Retained<AccessibilityElement>),
}

impl Container {
    fn object(&self) -> &AnyObject {
        match self {
            Self::Scroller(scroller) => scroller,
            Self::TabBar(bar) => bar,
        }
    }

    fn hold(&self, elements: &[Retained<AnyObject>]) {
        match self {
            Self::Scroller(scroller) => scroller.hold(elements),
            Self::TabBar(bar) => {
                let elements = NSArray::from_retained_slice(elements);
                // SAFETY: each object of UIKit has this setter, which takes an array.
                unsafe { msg_send![&**bar, setAccessibilityElements: &*elements] }
            }
        }
    }
}

impl Builder<'_> {
    fn add(&mut self, index: usize, item: &AccessItem) {
        let object = match item.role {
            AccessRole::NativeView(number) => {
                let mounted = ask_host(|host| host.native_view(number)).flatten();
                mounted.map(|mounted| mounted.view().retain().into())
            }
            AccessRole::Scroll(range) => self.scroller(index, item, range),
            AccessRole::TabBar => self.tab_bar(index, item),
            _ => self.element(item),
        };
        self.inside.entry(item.inside).or_default().extend(object);
    }

    fn scroller(
        &mut self,
        index: usize,
        item: &AccessItem,
        range: ScrollRange,
    ) -> Option<Retained<AnyObject>> {
        let known = self.before.scrollers.remove(&item.id);
        let scroller = known.or_else(|| Scroller::new(self.view))?;
        scroller.update(item.id, item.frame, range);
        self.known.scrollers.insert(item.id, scroller.clone());
        let container = Container::Scroller(scroller.clone());
        self.containers.insert(index, container);
        Some(scroller.into())
    }

    fn tab_bar(&mut self, index: usize, item: &AccessItem) -> Option<Retained<AnyObject>> {
        let known = self.before.tab_bars.remove(&item.id);
        // SAFETY: `UIAccessibilityElement` has these methods, with these types.
        let bar = unsafe {
            let bar = known.or_else(|| {
                let new = AccessibilityElement::alloc(MainThreadMarker::from(self.view));
                msg_send![new, initWithAccessibilityContainer: self.view]
            })?;
            let _: () = msg_send![&*bar, setIsAccessibilityElement: false];
            let _: () = msg_send![&*bar, setAccessibilityTraits: traits_of(item)];
            let _: () = msg_send![&*bar, setAccessibilityContainer: self.around(item)];
            bar
        };
        self.known.tab_bars.insert(item.id, bar.clone());
        let container = Container::TabBar(bar.clone());
        self.containers.insert(index, container);
        Some(bar.into())
    }

    fn around(&self, item: &AccessItem) -> &AnyObject {
        let around = item.inside.and_then(|around| self.containers.get(&around));
        around.map_or::<&AnyObject, _>(self.view, Container::object)
    }

    fn element(&mut self, item: &AccessItem) -> Option<Retained<AnyObject>> {
        let what = (item.id, item.row);
        let known = self.before.elements.remove(&what);
        let element = known.or_else(|| AccessElement::new(self.view, item.id))?;
        element.update(item, self.around(item));
        self.known.elements.insert(what, element.clone());
        Some(element.into())
    }

    fn finish(mut self) -> Retained<NSArray<AnyObject>> {
        for scroller in self.before.scrollers.values() {
            scroller.leave();
        }
        for (index, container) in &self.containers {
            let elements = self.inside.remove(&Some(*index));
            container.hold(&elements.unwrap_or_default());
        }
        let order = self.inside.remove(&None).unwrap_or_default();
        let order = NSArray::from_retained_slice(&order);
        self.known.order = Some(order.clone());
        CACHE.set(self.known);
        order
    }
}

impl AratuView {
    pub(super) fn current_elements(&self) -> Retained<NSArray<AnyObject>> {
        if let Some(known) = CACHE.with_borrow(|known| known.order.clone()) {
            return known;
        }
        let Some(items) = ask_host(|host| host.access_items()) else {
            return NSArray::new();
        };
        let mut builder = Builder {
            view: self,
            before: CACHE.take(),
            known: ElementCache::default(),
            inside: HashMap::new(),
            containers: HashMap::new(),
        };
        for (index, item) in items.iter().enumerate() {
            builder.add(index, item);
        }
        builder.finish()
    }
}
