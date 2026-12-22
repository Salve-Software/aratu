//! What a reader such as VoiceOver is told of a macOS window: an element for each thing shown.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use objc2::rc::{Allocated, Retained, Weak};
use objc2::runtime::{AnyObject, NSObject};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, extern_class, msg_send,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSNumber, NSString};
use raw_window_handle::RawWindowHandle;

/// Resizes a view with its superview, across and down.
const FOLLOWS_SIZE: usize = 2 | 16;

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    fn NSAccessibilityPostNotification(element: *mut AnyObject, notification: *const NSString);
}

/// What a reader asked of an element: to press it, or to step it up or down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Press(u64),
    Step(u64, bool),
}

/// What an element is to a reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Button,
    Text,
    Header,
    Image,
    Field,
    Toggle,
    Slider,
}

impl Kind {
    fn role(self) -> &'static str {
        match self {
            Self::Button => "AXButton",
            Self::Text => "AXStaticText",
            Self::Header => "AXHeading",
            Self::Image => "AXImage",
            Self::Field => "AXTextField",
            Self::Toggle => "AXCheckBox",
            Self::Slider => "AXSlider",
        }
    }
}

/// One thing shown, as a reader is told it: its place in points from the window's top left.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessNode {
    pub id: u64,
    pub frame: [f32; 4],
    pub kind: Kind,
    pub label: String,
    pub value: String,
    pub enabled: bool,
    pub selected: bool,
    pub on: Option<bool>,
}

extern_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NSResponder"]
    struct Responder;
);

extern_class!(
    #[unsafe(super(Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NSView"]
    struct View;
);

extern_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NSAccessibilityElement"]
    struct AccessibilityElement;
);

#[derive(Default)]
struct ViewState {
    nodes: RefCell<Vec<AccessNode>>,
    elements: RefCell<HashMap<u64, Retained<Element>>>,
    order: RefCell<Vec<Retained<Element>>>,
    read: Cell<bool>,
    told: Cell<bool>,
    asked: RefCell<Vec<Asked>>,
    wake: RefCell<Option<Box<dyn Fn()>>>,
}

define_class!(
    // SAFETY: `NSView` may be subclassed, and `AccessView` has no `Drop`.
    #[unsafe(super(View, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuAccessView"]
    #[ivars = ViewState]
    struct AccessView;

    impl AccessView {
        #[unsafe(method_id(initWithFrame:))]
        fn init_with_frame(this: Allocated<Self>, frame: CGRect) -> Option<Retained<Self>> {
            let this = this.set_ivars(ViewState::default());
            // SAFETY: `initWithFrame:` is the designated initializer of `NSView`.
            unsafe { msg_send![super(this), initWithFrame: frame] }
        }

        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, _point: CGPoint) -> Option<Retained<AnyObject>> {
            None
        }

        #[unsafe(method(isAccessibilityElement))]
        fn is_accessibility_element(&self) -> bool {
            false
        }

        #[unsafe(method_id(accessibilityChildren))]
        fn accessibility_children(&self) -> Retained<NSArray<Element>> {
            if !self.ivars().read.replace(true) {
                self.wake();
            }
            NSArray::from_retained_slice(&self.ivars().order.borrow())
        }

        #[unsafe(method_id(accessibilityHitTest:))]
        fn accessibility_hit_test(&self, point: CGPoint) -> Retained<NSObject> {
            let order = self.ivars().order.borrow();
            let hit = order.iter().rev().find(|element| contains(element.screen_frame(), point));
            match hit {
                Some(element) => Retained::into_super(Retained::into_super(element.clone())),
                None => {
                    let view = Retained::into_super(self.retain());
                    Retained::into_super(Retained::into_super(view))
                }
            }
        }
    }
);

impl AccessView {
    fn wake(&self) {
        if let Some(wake) = &*self.ivars().wake.borrow() {
            wake();
        }
    }

    fn ask(&self, asked: Asked) {
        self.ivars().asked.borrow_mut().push(asked);
        self.wake();
    }

    /// A rectangle of this view's in the screen's coordinates, as readers take them.
    fn to_screen(&self, rect: CGRect) -> CGRect {
        // SAFETY: `NSView` converts a rectangle to its window with a nil view, and `NSWindow`
        // converts one of its own to the screen; a view in no window keeps its rectangle.
        unsafe {
            let window: Option<Retained<AnyObject>> = msg_send![self, window];
            let Some(window) = window else {
                return rect;
            };
            let none: Option<&AnyObject> = None;
            let in_window: CGRect = msg_send![self, convertRect: rect, toView: none];
            msg_send![&*window, convertRectToScreen: in_window]
        }
    }
}

struct ElementState {
    id: Cell<u64>,
    rect: Cell<CGRect>,
    view: Weak<AccessView>,
}

define_class!(
    // SAFETY: `NSAccessibilityElement` may be subclassed, and `Element` has no `Drop`.
    #[unsafe(super(AccessibilityElement, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuAccessElement"]
    #[ivars = ElementState]
    struct Element;

    impl Element {
        #[unsafe(method(accessibilityFrame))]
        fn accessibility_frame(&self) -> CGRect {
            self.screen_frame()
        }

        #[unsafe(method_id(accessibilityParent))]
        fn accessibility_parent(&self) -> Option<Retained<NSObject>> {
            let view = self.ivars().view.load().map(Retained::into_super);
            view.map(|view| Retained::into_super(Retained::into_super(view)))
        }

        #[unsafe(method(accessibilityPerformPress))]
        fn press(&self) -> bool {
            self.ask(Asked::Press(self.ivars().id.get()))
        }

        #[unsafe(method(accessibilityPerformIncrement))]
        fn increment(&self) -> bool {
            self.ask(Asked::Step(self.ivars().id.get(), true))
        }

        #[unsafe(method(accessibilityPerformDecrement))]
        fn decrement(&self) -> bool {
            self.ask(Asked::Step(self.ivars().id.get(), false))
        }
    }
);

impl Element {
    fn new(view: &AccessView, id: u64) -> Option<Retained<Self>> {
        let state = ElementState {
            id: Cell::new(id),
            rect: Cell::new(CGRect::default()),
            view: Weak::new(view),
        };
        let this = Self::alloc(MainThreadMarker::from(view)).set_ivars(state);
        // SAFETY: `init` is the designated initializer of `NSAccessibilityElement`.
        unsafe { msg_send![super(this), init] }
    }

    fn screen_frame(&self) -> CGRect {
        let rect = self.ivars().rect.get();
        match self.ivars().view.load() {
            Some(view) => view.to_screen(rect),
            None => rect,
        }
    }

    fn ask(&self, asked: Asked) -> bool {
        let view = self.ivars().view.load();
        view.inspect(|view| view.ask(asked)).is_some()
    }

    /// Has the element say what `node` is.
    fn stand_for(&self, node: &AccessNode) {
        let [x, y, width, height] = node.frame.map(f64::from);
        self.ivars().rect.set(CGRect {
            origin: CGPoint { x, y },
            size: CGSize { width, height },
        });
        let role = NSString::from_str(node.kind.role());
        let label = NSString::from_str(&node.label);
        let value: Retained<NSObject> = match node.on {
            Some(on) => {
                Retained::into_super(Retained::into_super(NSNumber::new_i32(i32::from(on))))
            }
            None => Retained::into_super(NSString::from_str(&node.value)),
        };
        // SAFETY: the setters of the `NSAccessibility` protocol, which `NSAccessibilityElement`
        // adopts, take a string, a string, an object and two booleans.
        unsafe {
            let _: () = msg_send![self, setAccessibilityRole: &*role];
            let _: () = msg_send![self, setAccessibilityLabel: &*label];
            let _: () = msg_send![self, setAccessibilityValue: &*value];
            let _: () = msg_send![self, setAccessibilityEnabled: node.enabled];
            let _: () = msg_send![self, setAccessibilitySelected: node.selected];
        }
    }
}

fn contains(rect: CGRect, point: CGPoint) -> bool {
    let (left, top) = (rect.origin.x, rect.origin.y);
    (left..left + rect.size.width).contains(&point.x)
        && (top..top + rect.size.height).contains(&point.y)
}

/// The elements of a window that readers are told of, over its view and taking none of its input.
pub struct WindowAccess {
    view: Retained<AccessView>,
}

impl WindowAccess {
    /// Covers the window's view with one that tells readers what is shown; `wake` brings the
    /// event loop to what a reader asked, or to tell it what is shown once it first asks.
    pub fn attach(window: RawWindowHandle, wake: Box<dyn Fn()>) -> Option<Self> {
        let RawWindowHandle::AppKit(handle) = window else {
            return None;
        };
        // SAFETY: winit hands out the handle on the main thread, and the view it names lives as
        // long as the window, which outlives this.
        let parent: &View = unsafe { handle.ns_view.cast().as_ref() };
        let marker = MainThreadMarker::from(parent);
        // SAFETY: `NSView` has `bounds`, which is a rectangle.
        let bounds: CGRect = unsafe { msg_send![parent, bounds] };
        let view: Retained<AccessView> =
            // SAFETY: `initWithFrame:` takes a rectangle, as overridden above.
            unsafe { msg_send![AccessView::alloc(marker), initWithFrame: bounds] };
        view.ivars().wake.replace(Some(wake));
        // SAFETY: `NSView` takes a mask of how it resizes, and a subview to add on top.
        unsafe {
            let _: () = msg_send![&*view, setAutoresizingMask: FOLLOWS_SIZE];
            let _: () = msg_send![parent, addSubview: &*view];
        }
        Some(Self { view })
    }

    /// Whether readers are to be told what is shown: once at first, and always once one asked.
    pub fn wants_news(&self) -> bool {
        let state = self.view.ivars();
        state.read.get() || !state.told.get()
    }

    /// Tells readers what is shown now, if it is not what they were told.
    pub fn show(&self, nodes: Vec<AccessNode>) {
        let state = self.view.ivars();
        state.told.set(true);
        if *state.nodes.borrow() == nodes {
            return;
        }
        let mut before = state.elements.take();
        let mut elements = HashMap::with_capacity(nodes.len());
        let mut order = Vec::with_capacity(nodes.len());
        for node in &nodes {
            let element = before.remove(&node.id);
            let Some(element) = element.or_else(|| Element::new(&self.view, node.id)) else {
                continue;
            };
            element.stand_for(node);
            elements.insert(node.id, element.clone());
            order.push(element);
        }
        state.elements.replace(elements);
        state.order.replace(order);
        state.nodes.replace(nodes);
        let changed = NSString::from_str("AXLayoutChanged");
        let view: *const AccessView = &*self.view;
        // SAFETY: the view is alive, and the notification is a string AppKit copies.
        unsafe { NSAccessibilityPostNotification(view.cast_mut().cast(), &*changed) };
    }

    /// What readers asked since the last call, in order.
    pub fn take_asked(&self) -> Vec<Asked> {
        self.view.ivars().asked.take()
    }
}
