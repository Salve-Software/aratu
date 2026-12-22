//! Who owns the app's one view on an Apple system, and how UIKit's and AppKit's sides call it.

use std::cell::RefCell;
use std::time::Duration;

use dispatch2::{DispatchQueue, DispatchTime};
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_quartz_core::CALayer;
use raw_window_handle::RawWindowHandle;

use crate::gpu::Error;
use crate::guests::Seated;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchPhase {
    Began,
    Moved,
    Ended,
    Cancelled,
}

/// Where the app stands: in front and taking input, in sight and not taking it, or out of sight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Active,
    Inactive,
    Hidden,
}

/// A key that went down: its virtual key code, what it types, what it is alone, and what is held.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Press {
    pub code: u16,
    pub text: String,
    pub plain: String,
    pub shift: bool,
    pub alt: bool,
    pub command: bool,
}

/// What a text field holds: its text, and its selection and composition in UTF-16 units.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldText {
    pub text: String,
    pub selection: [i32; 2],
    pub composing: Option<[i32; 2]>,
}

/// What an element is to a reader; what is in a guest, by its number, tells for itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Button,
    Text,
    Header,
    Image,
    Field,
    Toggle,
    Slider,
    Guest(u32),
}

/// An element as VoiceOver reads it, with its frame in points from the view's top left corner.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessItem {
    pub id: u64,
    pub row: u64,
    pub frame: [f32; 4],
    pub kind: Kind,
    pub label: String,
    pub value: String,
    pub enabled: bool,
    pub picked: bool,
    pub on: Option<bool>,
}

/// What the app's one view tells its owner, always on the main thread.
pub trait Host {
    /// The view has a size for the first time.
    fn attached(&mut self, view: RawWindowHandle, geometry: Geometry);
    /// Whether the app has colors for when the system is dark; if not, it stays light for it.
    fn has_dark(&self) -> bool {
        false
    }
    fn resized(&mut self, geometry: Geometry);
    /// The display refreshed while the clock runs.
    fn refreshed(&mut self) {}
    /// Some thread called `wake`.
    fn woken(&mut self) {}
    /// A time given to `due_after` came.
    fn due(&mut self) {}
    /// Whether what changes place in the next frame can go along with what UIKit animates.
    fn slides(&self) -> bool {
        false
    }
    /// A finger, by the number it has until it lifts, or the mouse, in points from the top left.
    fn touch(&mut self, phase: TouchPhase, finger: Option<u32>, x: f32, y: f32);
    /// The view of the guest that takes what is done at a point, and the point from its corner.
    fn guest_at(&mut self, at: [f32; 2]) -> Option<(Seated, [f32; 2])> {
        let _ = at;
        None
    }
    /// The view of the guest known by a number.
    fn guest(&mut self, number: u32) -> Option<Seated> {
        let _ = number;
        None
    }
    /// A wheel or a trackpad scrolls what is under a point by so much.
    fn scrolled(&mut self, at: [f32; 2], by: [f32; 2]) {
        let _ = (at, by);
    }
    /// Fingers on a trackpad enlarged what is under a point by `scale` and turned it.
    fn spread(&mut self, at: [f32; 2], scale: f32, turn: f32) {
        let _ = (at, scale, turn);
    }
    /// The fingers that spread left the trackpad.
    fn spread_ended(&mut self) {}
    /// A key went down that no input method took.
    fn pressed(&mut self, press: Press) {
        let _ = press;
    }
    /// An input method wrote a text, in place of a range in UTF-16 units or of what is selected.
    fn typed(&mut self, text: String, over: Option<[i32; 2]>) {
        let _ = (text, over);
    }
    /// An input method shows what it has so far, and nothing once it gives up.
    fn composed(&mut self, text: String) {
        let _ = text;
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
    /// VoiceOver's escape gesture, or the mouse's button to go back; `true` when it led somewhere.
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
    /// The app came to the front, went behind something, out of sight, or back.
    fn stands(&mut self, standing: Standing) {
        let _ = standing;
    }
    /// The system is short of memory.
    fn short_of_memory(&mut self) {}
    /// What the system is to keep while the app is out of sight.
    fn save(&mut self) -> Vec<u8> {
        Vec::new()
    }
    /// What `save` gave the system, when the app comes back in a new process.
    fn restore(&mut self, saved: &[u8]) {
        let _ = saved;
    }
    /// The system opens the app with a link, maybe before `attached`.
    fn opened(&mut self, link: &str) {
        let _ = link;
    }
    /// The window is gone, or the app was told to stop: nothing is told after this.
    fn ended(&mut self) {}
}

thread_local! {
    static HOST: RefCell<Option<Box<dyn Host>>> = const { RefCell::new(None) };
    static AFTER: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(Vec::new()) };
}

/// Has `host` own the view from now on, or nobody.
pub(crate) fn set_host(host: Option<Box<dyn Host>>) {
    HOST.set(host);
}

/// Calls the host's `woken` on the main thread, soon; any thread may call it.
pub fn wake() {
    DispatchQueue::main().exec_async(|| with_host(|host| host.woken()));
}

/// Calls the host's `due` on the main thread once `delay` has passed.
pub fn due_after(delay: Duration) {
    let when = DispatchTime::try_from(delay).unwrap_or(DispatchTime::NOW);
    let _ = DispatchQueue::main().after(when, || with_host(|host| host.due()));
}

pub(crate) fn with_host(f: impl FnOnce(&mut dyn Host)) {
    HOST.with_borrow_mut(|host| {
        if let Some(host) = host {
            f(host.as_mut());
        }
    });
    for act in AFTER.take() {
        act();
    }
}

fn is_busy() -> bool {
    HOST.with(|host| host.try_borrow_mut().is_err())
}

/// Runs `act` once no call of the host is under way: now, or as soon as the one that led here ends.
pub fn after_host(act: impl FnOnce() + 'static) {
    match is_busy() {
        true => AFTER.with_borrow_mut(|after| after.push(Box::new(act))),
        false => act(),
    }
}

/// Calls the host now, or soon when a call of the host itself is what led here.
pub(crate) fn tell(f: impl FnOnce(&mut dyn Host) + Send + 'static) {
    match is_busy() {
        true => DispatchQueue::main().exec_async(move || with_host(f)),
        false => with_host(f),
    }
}

/// What the host answers, or nothing while a call of it is what led here.
pub(crate) fn ask<T>(f: impl FnOnce(&mut dyn Host) -> T) -> Option<T> {
    let mut answer = None;
    if !is_busy() {
        with_host(|host| answer = Some(f(host)));
    }
    answer
}

/// The layer of the window's view, where the backends hang their own.
pub(crate) fn host_layer(window: RawWindowHandle) -> Result<Retained<CALayer>, Error> {
    let layer: Option<Retained<CALayer>> = match window {
        RawWindowHandle::AppKit(handle) => {
            // SAFETY: the handle names the window's `NSView`, which its host keeps alive for as
            // long as the window exists.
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
