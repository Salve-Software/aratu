//! The interface between the system's view and its owner, shared by UIKit and AppKit.

#[cfg_attr(hosted, path = "host/several.rs")]
#[cfg_attr(not(hosted), path = "host/alone.rs")]
pub mod turns;

use std::cell::RefCell;
use std::mem::ManuallyDrop;
use std::time::{Duration, Instant};

use dispatch2::{DispatchQueue, DispatchTime};
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_quartz_core::CALayer;
use raw_window_handle::RawWindowHandle;

use crate::gpu::Error;
use crate::native_views::MountedView;
use turns::AppId;
#[cfg(hosted)]
use turns::Kept;

/// What the user set for all apps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    pub reduced_motion: bool,
    pub bold_text: bool,
    pub more_contrast: bool,
    pub reduced_transparency: bool,
}

/// The size of the view in pixels, its scale, its safe area with and without the keyboard, and its
/// traits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub safe_area: [f32; 4],
    pub bottom_bar: f32,
    pub dark: bool,
    pub text_scale: f32,
    pub preferences: Preferences,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchPhase {
    Began,
    Moved,
    Ended,
    Cancelled,
}

/// A touch in points from the top left, or the mouse if it has no finger number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub phase: TouchPhase,
    pub finger: Option<u32>,
    pub at: [f32; 2],
    pub time: Instant,
}

/// Whether the app is active, visible or hidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppState {
    Active,
    Inactive,
    Hidden,
}

/// A key press: its virtual key code, its characters with and without modifiers, and the modifiers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyPress {
    pub code: u16,
    pub text: String,
    pub unmodified: String,
    pub shift: bool,
    pub alt: bool,
    pub command: bool,
}

/// The content of a text field; selection and composition are in UTF-16 units.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldText {
    pub text: String,
    pub selection: [i32; 2],
    pub composing: Option<[i32; 2]>,
}

/// The role of an accessibility element; a native view exposes its own elements.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AccessRole {
    Button,
    Link,
    Tab,
    TabBar,
    Text,
    Header,
    Image,
    Field(FieldAccess),
    Toggle,
    Slider,
    Scroll(ScrollRange),
    NativeView(u32),
}

/// What a reader is told of a text field, besides its text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FieldAccess {
    pub is_multiline: bool,
    pub is_secure: bool,
    pub is_edited: bool,
}

/// How far a scroll element is scrolled, and how far it can be, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollRange {
    pub horizontal: bool,
    pub is_mirrored: bool,
    pub scrolled: f64,
    pub extent: f64,
    pub is_list: bool,
}

/// An accessibility element, with its frame in points from the top left of the view. `inside` is
/// the index of the scroll element around it, and `actions` the names of what else it does.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessItem {
    pub id: u64,
    pub row: u64,
    pub inside: Option<usize>,
    pub frame: [f32; 4],
    pub role: AccessRole,
    pub label: String,
    pub value: String,
    pub enabled: bool,
    pub selected: bool,
    pub checked: Option<bool>,
    pub actions: Vec<String>,
}

/// Receives the events of the view, always on the main thread.
pub trait Host {
    /// Called once the view has a size.
    fn attached(&mut self, view: RawWindowHandle, geometry: Geometry);
    /// Returns whether the app is dark whatever the system is, or `None` if it follows it.
    fn forced_dark(&self) -> Option<bool> {
        Some(false)
    }
    fn resized(&mut self, geometry: Geometry);
    /// Called on every vsync while the clock runs.
    fn vsync(&mut self) {}
    /// Called after `wake`.
    fn woken(&mut self) {}
    /// Called when the delay given to `due_after` ends.
    fn timer_fired(&mut self) {}
    /// Returns whether the next frame can be animated along with UIKit.
    fn animates_with_keyboard(&self) -> bool {
        false
    }
    fn touch(&mut self, touch: Touch);
    /// Returns whether the app wants each point that a finger goes through.
    fn follows_closely(&self, finger: u32) -> bool {
        let _ = finger;
        false
    }
    /// The points that a finger followed closely went through, each with its time.
    fn traced(&mut self, finger: u32, points: &[([f32; 2], Instant)]) {
        let _ = (finger, points);
    }
    /// Returns the native view at a point, and the point in its coordinates.
    fn native_view_at(&mut self, at: [f32; 2]) -> Option<(MountedView, [f32; 2])> {
        let _ = at;
        None
    }
    /// Returns the glass at a point that answers to a finger, and the point in its coordinates.
    fn glass_at(&mut self, at: [f32; 2]) -> Option<(MountedView, [f32; 2])> {
        let _ = at;
        None
    }
    /// Returns whether a drag that starts on the native view at a point can move what is around it.
    fn can_drag_around(&mut self, at: [f32; 2], travel: [f32; 2]) -> bool {
        let _ = (at, travel);
        false
    }
    /// Returns how far above the keyboard the finger takes hold of it, if it drags it.
    fn keyboard_reach(&mut self, finger: u32, to: [f32; 2]) -> Option<f32> {
        let _ = (finger, to);
        None
    }
    /// Returns the native view with this number.
    fn native_view(&mut self, number: u32) -> Option<MountedView> {
        let _ = number;
        None
    }
    /// A wheel or trackpad scroll over a point.
    fn scrolled(&mut self, at: [f32; 2], by: [f32; 2]) {
        let _ = (at, by);
    }
    /// A trackpad pinch over a point: the scale and the rotation since the last call.
    fn pinched(&mut self, at: [f32; 2], scale: f32, turn: f32) {
        let _ = (at, scale, turn);
    }
    fn pinch_ended(&mut self) {}
    /// A key press that no input method handled.
    fn key_pressed(&mut self, press: KeyPress) {
        let _ = press;
    }
    /// Text from an input method, which replaces a range in UTF-16 units, or the selection.
    fn text_typed(&mut self, text: String, over: Option<[i32; 2]>) {
        let _ = (text, over);
    }
    /// The text being composed by an input method; empty when it is cancelled.
    fn composition_changed(&mut self, text: String) {
        let _ = text;
    }
    /// The field being edited changed in the system's editor.
    fn field_edited(&mut self, field: FieldText) {
        let _ = field;
    }
    /// The system filled in a field that is not the one being edited.
    fn field_filled(&mut self, number: u32, text: String) {
        let _ = (number, text);
    }
    /// The system went on to another field by itself.
    fn field_focused(&mut self, number: u32) {
        let _ = number;
    }
    fn menu_closed(&mut self) {}
    /// A native view took the keyboard from the field being edited.
    fn focus_lost(&mut self) {}
    /// The keyboard of an iPhone comes, goes, or is for another field.
    fn keyboard_moves(&mut self) {}
    /// Return or Escape was pressed in the field being edited.
    fn editing_finished(&mut self, submitted: bool) {
        let _ = submitted;
    }
    /// Returns the accessibility elements in reading order.
    fn access_items(&mut self) -> Vec<AccessItem> {
        Vec::new()
    }
    /// The accessibility escape gesture or the mouse's back button. Returns whether it was handled.
    /// The status bar of an iPhone was tapped, which scrolls to the top.
    fn status_bar_tapped(&mut self) {}
    fn go_back(&mut self) -> bool {
        false
    }
    /// An assistive technology activated an element. Returns whether it was handled.
    fn access_activated(&mut self, id: u64) -> bool {
        let _ = id;
        false
    }
    /// The accessibility focus moved to an element, which may need to be scrolled into view.
    fn access_focused(&mut self, id: u64) {
        let _ = id;
    }
    /// An assistive technology asked to scroll from the element with this id.
    fn access_scrolled(&mut self, id: u64, direction: isize) -> bool {
        let _ = (id, direction);
        false
    }
    /// An assistive technology scrolled the scroll element with this id to a place, in points.
    fn access_scrolled_to(&mut self, id: u64, place: f64) {
        let _ = (id, place);
    }
    /// An assistive technology incremented or decremented an element.
    fn access_adjusted(&mut self, id: u64, up: bool) {
        let _ = (id, up);
    }
    /// An assistive technology chose one of the actions of an element by its name.
    fn access_performed(&mut self, id: u64, action: usize) {
        let _ = (id, action);
    }
    /// The app was activated, deactivated or hidden.
    fn state_changed(&mut self, standing: AppState) {
        let _ = standing;
    }
    /// The system is low on memory.
    fn memory_warning(&mut self) {}
    /// Returns the state to restore later, when the app goes to the background.
    fn save_state(&mut self) -> Vec<u8> {
        Vec::new()
    }
    /// Restores what `save` returned, after a restart.
    fn restore_state(&mut self, saved: &[u8]) {
        let _ = saved;
    }
    /// The app was opened with a link, possibly before `attached`.
    fn link_opened(&mut self, link: &str) {
        let _ = link;
    }
    /// The window closed; nothing is called after this.
    fn closed(&mut self) {}
    /// Called as the turns of the app begin, and as they end before those of another one.
    #[cfg(hosted)]
    fn set_current(&mut self, is_current: bool);
    /// Returns whether a drag from a point moves something in the app, and so nothing around it.
    #[cfg(hosted)]
    fn takes_drag(&mut self, at: [f32; 2], travel: [f32; 2]) -> bool;
}

thread_local! {
    // Never dropped with the thread: as a process exits, the thread locals that an app needs may be gone.
    static HOST: RefCell<ManuallyDrop<Option<Box<dyn Host>>>> =
        const { RefCell::new(ManuallyDrop::new(None)) };
    static DEFERRED: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn set_host(host: Option<Box<dyn Host>>) {
    drop(ManuallyDrop::into_inner(
        HOST.replace(ManuallyDrop::new(host)),
    ));
}

#[cfg(hosted)]
fn take_host() -> Option<Box<dyn Host>> {
    ManuallyDrop::into_inner(HOST.take())
}

#[cfg(hosted)]
fn keep_per_app(kept: &mut Kept) {
    kept.ref_cell(&HOST, ManuallyDrop::new(None));
    kept.ref_cell(&DEFERRED, Vec::new());
}

/// Calls the `woken` of the host of an app on the main thread soon; can be called from any thread.
pub fn wake(app: AppId) {
    let wake = || with_host(|host| host.woken());
    DispatchQueue::main().exec_async(move || app.run_soon(wake));
}

/// Calls the host's `due` on the main thread after a delay.
pub fn start_timer(delay: Duration) {
    let when = DispatchTime::try_from(delay).unwrap_or(DispatchTime::NOW);
    let (app, fire) = (AppId::current(), || with_host(|host| host.timer_fired()));
    let _ = DispatchQueue::main().after(when, move || app.run_soon(fire));
}

pub(crate) fn with_host(f: impl FnOnce(&mut dyn Host)) {
    HOST.with_borrow_mut(|host| {
        if let Some(host) = &mut **host {
            f(host.as_mut());
        }
    });
    for act in DEFERRED.take() {
        act();
    }
}

fn is_busy() -> bool {
    HOST.with(|host| host.try_borrow_mut().is_err())
}

/// Runs `act` when no host call is in progress: now, or when the current one returns.
pub fn after_host(act: impl FnOnce() + 'static) {
    if is_busy() {
        DEFERRED.with_borrow_mut(|deferred| deferred.push(Box::new(act)));
    } else {
        act();
    }
}

/// Gives a link to the app, as if it had been opened with it. Only for the main thread.
pub fn open_link(link: String) {
    notify_host(move |host| host.link_opened(&link));
}

pub(crate) fn notify_host(f: impl FnOnce(&mut dyn Host) + Send + 'static) {
    if is_busy() {
        let app = AppId::current();
        DispatchQueue::main().exec_async(move || app.run_soon(move || with_host(f)));
    } else {
        with_host(f);
    }
}

pub(crate) fn ask_host<T>(f: impl FnOnce(&mut dyn Host) -> T) -> Option<T> {
    let mut answer = None;
    if !is_busy() {
        with_host(|host| answer = Some(f(host)));
    }
    answer
}

pub(crate) fn host_layer(window: RawWindowHandle) -> Result<Retained<CALayer>, Error> {
    let layer: Option<Retained<CALayer>> = match window {
        RawWindowHandle::AppKit(handle) => {
            // SAFETY: the handle names the window's `NSView`, alive as long as the window.
            let view: &AnyObject = unsafe { handle.ns_view.cast().as_ref() };
            // SAFETY: `NSView` has both methods; `layer` returns a `CALayer` or nil.
            unsafe {
                let _: () = msg_send![view, setWantsLayer: true];
                msg_send![view, layer]
            }
        }
        RawWindowHandle::UiKit(handle) => {
            // SAFETY: as above, for the `UIView`, whose `layer` is never nil.
            let view: &AnyObject = unsafe { handle.ui_view.cast().as_ref() };
            // SAFETY: `UIView` has `layer`, which returns a `CALayer`.
            unsafe { msg_send![view, layer] }
        }
        _ => None,
    };
    layer.ok_or(Error::UnsupportedWindow)
}
