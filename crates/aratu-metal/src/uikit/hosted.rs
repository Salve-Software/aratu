//! The view of an app that another app shows. `AratuViewController`, in Objective-C, owns it.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::Arc;

use objc2::rc::{Retained, Weak};
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, class, msg_send};
use objc2_core_foundation::{CGPoint, CGRect};
use objc2_foundation::NSString;

use super::appearance::update_appearance;
use super::drags::recognize_drags;
use super::keyboard::observe_keyboard;
use super::preferences::{observe_preferences, update_preferences};
use super::view::AratuView;
use super::{VIEW, status_bar};
use crate::host::turns::{AppId, Kept};
use crate::host::{AppState, Host, after_host, ask_host, notify_host, set_host, with_host};

type StartApp = Box<dyn FnOnce(AppId) -> Option<Box<dyn Host>>>;
type OnChange = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
pub(super) struct Around {
    app: Cell<AppId>,
    controller: RefCell<Option<Weak<AnyObject>>>,
    start: RefCell<Option<StartApp>>,
    state: Cell<Option<AppState>>,
    given: RefCell<Option<String>>,
    can_leave: Cell<bool>,
    on_change: RefCell<Option<OnChange>>,
}

/// Returns an `AratuView` with a reference that is the caller's. Once it has a size, `start` makes its
/// app, which is the current one from then on.
pub fn open_view(start: impl FnOnce(AppId) -> Option<Box<dyn Host>> + 'static) -> *mut c_void {
    let Some(main) = MainThreadMarker::new() else {
        return std::ptr::null_mut();
    };
    // SAFETY: `initWithFrame:` is the initializer of the class, and `UIView` has the setter.
    let view: Option<Retained<AratuView>> = unsafe {
        let view: Option<Retained<AratuView>> =
            msg_send![AratuView::alloc(main), initWithFrame: CGRect::default()];
        if let Some(view) = &view {
            let _: () = msg_send![&**view, setMultipleTouchEnabled: true];
        }
        view
    };
    let Some(view) = view else {
        return std::ptr::null_mut();
    };
    let mut kept = Kept::default();
    super::keep_per_app(&mut kept, &view);
    view.around().app.set(AppId::open(kept));
    view.around().start.replace(Some(Box::new(start)));
    Retained::into_raw(view).cast()
}

// The app of a view, or of a recognizer, by the view that it is in.
pub(super) fn app_of(thing: &AnyObject) -> AppId {
    let next = |thing: &Retained<AnyObject>| -> Option<Retained<AnyObject>> {
        // SAFETY: a recognizer has a `view`, and a view its `superview`. Both may be nil.
        unsafe {
            if msg_send![&**thing, isKindOfClass: class!(UIGestureRecognizer)] {
                msg_send![&**thing, view]
            } else {
                msg_send![&**thing, superview]
            }
        }
    };
    let mut around = std::iter::successors(Some(thing.retain()), next);
    let app = around.find_map(|thing| Some(thing.downcast::<AratuView>().ok()?.around().app.get()));
    app.unwrap_or_default()
}

pub(super) fn controller_of(view: &AratuView) -> Option<Retained<AnyObject>> {
    view.around().controller.borrow().as_ref()?.load()
}

fn observe_once() {
    thread_local! {
        static IS_OBSERVED: Cell<bool> = const { Cell::new(false) };
    }
    if !IS_OBSERVED.replace(true) {
        observe_keyboard();
        observe_preferences();
    }
}

impl AratuView {
    fn around(&self) -> &Around {
        &self.ivars().around
    }

    pub(super) fn is_started(&self) -> bool {
        self.around().start.borrow().is_none()
    }

    pub(super) fn start_app(&self) {
        let Some(start) = self.around().start.take() else {
            return;
        };
        status_bar::listen_to_status_bar(self);
        recognize_drags(self, MainThreadMarker::from(self));
        observe_once();
        update_preferences();
        set_host(start(self.around().app.get()));
        update_appearance();
    }

    pub(super) fn tell_first_state(&self) {
        if let Some(state) = self.around().state.get() {
            with_host(|host| host.state_changed(state));
        }
    }

    pub(super) fn set_controller(&self, controller: &AnyObject) {
        let controller = Weak::new(controller);
        self.around().controller.replace(Some(controller));
    }

    pub(super) fn set_state(&self, state: AppState) {
        let before = self.around().state.replace(Some(state));
        if self.is_started() && before != Some(state) {
            app_of(self).run_soon(move || {
                update_preferences();
                notify_host(move |host| host.state_changed(state));
            });
        }
        status_bar::share_taps(self);
    }

    fn tell_app(&self) {
        let on_change = self.around().on_change.borrow().clone();
        if let Some(on_change) = on_change {
            on_change();
        }
    }

    pub(super) fn give(&self, json: Option<&NSString>) {
        let json = json.map(ToString::to_string);
        if *self.around().given.borrow() != json {
            self.around().given.replace(json);
            self.tell_app();
        }
    }

    pub(super) fn set_can_leave(&self, can_leave: bool) {
        if self.around().can_leave.replace(can_leave) != can_leave {
            self.tell_app();
        }
    }

    pub(super) fn close(&self) {
        self.around().controller.take();
        self.around().start.take();
        self.around().on_change.take();
        self.around().app.get().close();
    }
}

pub(super) fn takes_drag(at: CGPoint, to: CGPoint) -> bool {
    let travel = [to.x - at.x, to.y - at.y].map(|by| by as f32);
    let at = [at.x, at.y].map(|side| side as f32);
    ask_host(|host| host.takes_drag(at, travel)) == Some(true)
}

fn with_view<R>(ask: impl FnOnce(&Around) -> R) -> Option<R> {
    let view = VIEW.with_borrow(Clone::clone);
    view.map(|view| ask(view.around()))
}

fn tell_controller(tell: impl FnOnce(&AnyObject) + 'static) {
    after_host(move || {
        let view = VIEW.with_borrow(Clone::clone);
        if let Some(controller) = view.as_deref().and_then(controller_of) {
            tell(&controller);
        }
    });
}

/// What the current app and the one around it tell each other.
pub mod around {
    use super::{AnyObject, Arc, NSString, msg_send, tell_controller, with_view};

    /// Returns what the app around gives.
    pub fn given() -> Option<String> {
        with_view(|around| around.given.borrow().clone()).flatten()
    }

    /// Calls `on_change` when `given` or `can_leave` is another.
    pub fn follow(on_change: impl Fn() + Send + Sync + 'static) {
        with_view(|around| around.on_change.replace(Some(Arc::new(on_change))));
    }

    /// Returns whether the app around shows something else once this one is left.
    pub fn can_leave() -> bool {
        with_view(|around| around.can_leave.get()) == Some(true)
    }

    /// Tells the app around something. Returns whether there is one.
    pub fn answer(json: &str) -> bool {
        let json = NSString::from_str(json);
        tell_controller(move |controller: &AnyObject| {
            // SAFETY: `AratuViewController` has the method, which takes a text.
            unsafe { msg_send![controller, aratu_answer: &*json] }
        });
        true
    }

    /// Closes the screen of the app around that this app is.
    pub fn leave() {
        tell_controller(|controller: &AnyObject| {
            // SAFETY: `AratuViewController` has the method, which takes nothing.
            unsafe { msg_send![controller, aratu_leave] }
        });
    }
}
