//! Platform shell: window, input and the decision of when to draw a frame.

#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(any(
    not(any(target_vendor = "apple", target_os = "android")),
    all(target_os = "macos", feature = "wgpu")
))]
mod desktop;
#[cfg_attr(
    not(any(target_os = "android", target_os = "ios", test)),
    expect(
        dead_code,
        reason = "only the mobile platforms edit in a field of their own"
    )
)]
mod mirror;
mod native;
#[cfg(any(target_os = "android", test))]
mod numbers;
#[cfg(any(target_os = "android", test))]
mod openings;
#[cfg(any(target_os = "android", test))]
mod seats;
mod session;
#[cfg(any(target_os = "android", test))]
mod slide;
mod stats;
pub mod trace;

use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use aratu_scene::{HitArea, Rgba, Scene};

#[cfg(target_os = "android")]
pub use aratu_android::AndroidApp;
pub use aratu_fonts::FontFamily;
pub use native::NativeView;
pub use stats::{FrameSample, Report};

/// Gives the shell the activity it runs in; an Android entry point calls it before `run`.
#[cfg(target_os = "android")]
pub fn set_activity(activity: AndroidApp) {
    android::set_activity(activity);
}

/// Writes the function that Android's activity starts an app by: `run` is called with no arguments, on
/// a thread of its own, and returns what `aratu_shell::run` does. On other systems it is nothing.
#[macro_export]
macro_rules! android_main {
    ($run:expr) => {
        #[cfg(target_os = "android")]
        #[allow(
            unsafe_code,
            reason = "the activity finds the entry point by its exported name"
        )]
        #[unsafe(no_mangle)]
        fn android_main(activity: $crate::AndroidApp) {
            $crate::set_activity(activity);
            let run = $run;
            if let Err(error) = run() {
                eprintln!("{}: {error}", env!("CARGO_PKG_NAME"));
            }
        }
    };
}

/// Which backend draws the window. `Auto` is `Adaptive` on macOS and iOS, `Wgpu` elsewhere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backend {
    #[default]
    Auto,
    Wgpu,
    Metal,
    Surface,
    Layers,
    Adaptive,
}

pub struct Config {
    pub title: String,
    pub size: (f32, f32),
    pub resizable: bool,
    pub background: Rgba,
    pub dark_background: Option<Rgba>,
    pub largest_text: f32,
    pub font: Option<&'static FontFamily>,
    pub max_frames: Option<u64>,
    pub on_first_frame: Option<fn()>,
    pub backend: Backend,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            title: "Aratu".into(),
            size: (1200.0, 800.0),
            resizable: true,
            background: Rgba::WHITE,
            dark_background: None,
            largest_text: 2.0,
            font: None,
            max_frames: None,
            on_first_frame: None,
            backend: Backend::Auto,
        }
    }
}

impl Config {
    /// The window's color in an appearance; the dark one only for an app that has one.
    pub fn background_in(&self, appearance: Appearance) -> Rgba {
        match (appearance, self.dark_background) {
            (Appearance::Dark, Some(dark)) => dark,
            _ => self.background,
        }
    }

    /// How much larger than written the app's text is, as the system asks, up to `largest_text`.
    pub(crate) fn text_scale_in(&self, system: f32) -> f32 {
        system.min(self.largest_text)
    }

    /// How the app is shown with the system as it is: light, unless it has a dark background.
    pub(crate) fn appearance_in(&self, system: Appearance) -> Appearance {
        match self.dark_background {
            Some(_) => system,
            None => Appearance::Light,
        }
    }
}

/// Margins measured inwards from each edge, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Insets {
    pub const fn all(value: f32) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }
}

impl std::ops::Add for Insets {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            top: self.top + other.top,
            right: self.right + other.right,
            bottom: self.bottom + other.bottom,
            left: self.left + other.left,
        }
    }
}

/// Where the app stands: in front and taking input, in sight and not taking it, or out of sight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Life {
    #[default]
    Active,
    Inactive,
    Hidden,
}

/// Whether the system shows things light or dark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub safe_area: Insets,
    pub appearance: Appearance,
    pub text_scale: f32,
}

/// What is down: the mouse, or a finger by a number it keeps until it is lifted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    Mouse,
    Touch(u32),
}

/// A key an app reacts to beyond the text it types; `Character` comes with a shortcut's modifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Enter,
    Escape,
    Tab,
    Character(char),
}

/// The modifier keys held; `command` is ⌘ on Apple platforms and Ctrl elsewhere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub alt: bool,
    pub command: bool,
}

/// The system's back gesture on its way, before it goes back or not: how far, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BackPreview {
    Began,
    Moved(f32),
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Down {
        x: f32,
        y: f32,
        pointer: Pointer,
    },
    Move {
        x: f32,
        y: f32,
        pointer: Pointer,
    },
    Up {
        x: f32,
        y: f32,
        pointer: Pointer,
    },
    Cancel,
    Back,
    BackPreview(BackPreview),
    Scroll {
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
    },
    Pinch {
        x: f32,
        y: f32,
        scale: f32,
        turn: f32,
    },
    PinchEnd,
    Life(Life),
    LowMemory,
    Resize,
    Key {
        key: Key,
        modifiers: Modifiers,
    },
    Text(String),
    Compose(String),
    Edit(EditState),
    MenuClosed,
    Woken,
}

/// What a text field holds: its text, and its selection and composition in bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditState {
    pub text: String,
    pub anchor: usize,
    pub cursor: usize,
    pub composing: Option<Range<usize>>,
}

/// The kind of text a field takes: its soft keyboard, and whether it capitalizes and corrects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Keyboard {
    #[default]
    Text,
    Number,
    Decimal,
    Phone,
    Email,
    Url,
}

/// A field that takes text, or is only selected: its caret, frame, font size, menu and loupe.
#[derive(Clone, Debug, PartialEq)]
pub struct TextInput {
    pub caret: [f32; 4],
    pub frame: [f32; 4],
    pub size: f32,
    pub state: EditState,
    pub keyboard: Keyboard,
    pub secure: bool,
    pub multiline: bool,
    pub read_only: bool,
    pub menu: Option<[f32; 4]>,
    pub loupe: Option<[f32; 4]>,
}

/// Has the shell come back to the app from any thread, by `Input::Woken`: what it waits for came.
#[derive(Clone)]
pub struct Waker(Arc<dyn Fn() + Send + Sync>);

impl Waker {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Arc::new(wake))
    }

    pub fn wake(&self) {
        (self.0)();
    }
}

impl std::fmt::Debug for Waker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Waker")
    }
}

/// What an element is to an assistive technology; a guest, by its number, tells for itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Text,
    Header,
    Button,
    Image,
    TextField,
    Scroll,
    Guest(u32),
}

/// An element as it is read: `row` tells apart what it shows in turns, `inside` is what scrolls it.
#[derive(Clone, Debug, PartialEq)]
pub struct Access {
    pub id: u64,
    pub row: u64,
    pub frame: [f32; 4],
    pub role: Role,
    pub label: String,
    pub value: String,
    pub field: Option<AccessField>,
    pub scroll: Option<AccessScroll>,
    pub inside: Option<usize>,
    pub state: AccessState,
    pub index: Option<u32>,
}

/// What else an element is: checked or not, off, picked among others, or a value to step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AccessState {
    pub checked: Option<bool>,
    pub off: bool,
    pub picked: bool,
    pub steps: bool,
}

/// A text field as it is written in; `selection` is there with the focus, in UTF-16 units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccessField {
    pub selection: Option<[usize; 2]>,
    pub secure: bool,
    pub multiline: bool,
}

/// How far a scroll element is scrolled, and can be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AccessScroll {
    pub across: bool,
    pub scrolled: f64,
    pub extent: f64,
    pub rows: Option<u32>,
}

impl AccessScroll {
    /// Whether there is more to see `on`, or back.
    pub fn goes(&self, on: bool) -> bool {
        match on {
            true => self.scrolled < self.extent,
            false => self.scrolled > 0.0,
        }
    }
}

/// The innermost scroll element around the one `at` a place that goes `on` or back, `across` or not.
pub fn scroll_around(
    read: &[Access],
    at: usize,
    across: Option<bool>,
    on: bool,
) -> Option<&Access> {
    let outward = |around: &&Access| around.inside.map(|at| &read[at]);
    std::iter::successors(outward(&read.get(at)?), outward).find(|around| {
        let goes = |scroll: AccessScroll| {
            across.is_none_or(|across| across == scroll.across) && scroll.goes(on)
        };
        around.scroll.is_some_and(goes)
    })
}

/// What an assistive technology asks of an element; `Mark` has a line drawn around it.
#[derive(Clone, Debug, PartialEq)]
pub enum AccessAction {
    Activate,
    PageBack,
    PageOn,
    Reveal,
    Step(bool),
    Write(String),
    Mark { color: Rgba, width: f32 },
}

/// What the app asked of the shell during one call.
#[derive(Debug, Default)]
pub(crate) struct Wants {
    pub(crate) frame: bool,
    pub(crate) frame_at: Option<Instant>,
    pub(crate) text_input: Option<Option<TextInput>>,
    pub(crate) keyboard: bool,
    pub(crate) access_changed: bool,
    pub(crate) screen: bool,
    pub(crate) back: Option<bool>,
    pub(crate) long_press: bool,
    pub(crate) views: Vec<native::News>,
}

pub struct Cx<'a> {
    pub scene: &'a mut Scene,
    pub view: View,
    wants: &'a mut Wants,
    waker: &'a Waker,
}

impl Cx<'_> {
    pub fn request_frame(&mut self) {
        self.wants.frame = true;
    }

    /// Asks for a frame no earlier than `at`; the earliest of several asks wins.
    pub fn request_frame_at(&mut self, at: Instant) {
        let wants = &mut self.wants;
        wants.frame_at = Some(wants.frame_at.map_or(at, |earlier| earlier.min(at)));
    }

    /// Tells the field that takes text whenever it changes, and `None` when there is none.
    pub fn set_text_input(&mut self, input: Option<TextInput>) {
        self.wants.text_input = Some(input);
    }

    /// Brings the soft keyboard back for the field that takes text, if the user put it away.
    pub fn show_keyboard(&mut self) {
        self.wants.keyboard = true;
    }

    /// Whether going back leads somewhere `inside` the app; when not, the system leaves it.
    pub fn set_back(&mut self, inside: bool) {
        self.wants.back = Some(inside);
    }

    /// Has a view of the system's show wherever the scene has the guest of this number.
    pub fn show_view(&mut self, number: u32, view: NativeView) {
        self.wants.views.push((number, Some(view)));
    }

    /// Lets go of the view that the guest of this number had, as it left the scene.
    pub fn drop_view(&mut self, number: u32) {
        self.wants.views.push((number, None));
    }

    /// Something took a long press, which the user feels on Android.
    pub fn long_pressed(&mut self) {
        self.wants.long_press = true;
    }

    pub fn waker(&self) -> Waker {
        self.waker.clone()
    }

    /// What `App::access` returns changed: an assistive technology reads it again.
    pub fn access_changed(&mut self) {
        self.wants.access_changed = true;
    }

    /// Another screen came in: an assistive technology goes to the first element it reads.
    pub fn screen_changed(&mut self) {
        self.wants.screen = true;
        self.wants.access_changed = true;
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Tick {
    pub frame: u64,
    pub time: Duration,
    pub delta: Duration,
    pub previous: Option<FrameSample>,
}

/// The app as the shell sees it: builds the scene, reacts to input and animates.
pub trait App {
    fn start(&mut self, cx: &mut Cx);

    fn input(&mut self, cx: &mut Cx, input: Input) {
        let _ = (cx, input);
    }

    /// Runs before each drawn frame; returning `true` asks for the next one.
    fn frame(&mut self, cx: &mut Cx, tick: Tick) -> bool {
        let _ = (cx, tick);
        false
    }

    /// What an assistive technology may read, in reading order.
    fn access(&mut self) -> Vec<Access> {
        Vec::new()
    }

    /// The number of the guest that takes what is done at a point, and the point from its corner.
    fn guest_at(&mut self, scene: &Scene, x: f32, y: f32) -> Option<(u32, [f32; 2])> {
        let _ = (scene, x, y);
        None
    }

    /// Where what is done goes to each guest, by their numbers, for a system that hands it to them.
    fn guest_reaches(&mut self, scene: &Scene) -> Vec<(u32, HitArea)> {
        let _ = scene;
        Vec::new()
    }

    /// An assistive technology asks something of the element `id`.
    fn assist(&mut self, cx: &mut Cx, id: u64, action: AccessAction) {
        let _ = (cx, id, action);
    }

    /// What the system is to keep while the app is out of sight, to give back if it ends it.
    fn save(&mut self) -> Vec<u8> {
        Vec::new()
    }

    /// What `save` gave the system the last time, before `start`, when the system ended the app.
    fn restore(&mut self, saved: &[u8]) {
        let _ = saved;
    }

    /// The system opens the app with a link, before `start` when it is what the app starts for.
    fn open(&mut self, link: &str) {
        let _ = link;
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[cfg(any(
        not(any(target_vendor = "apple", target_os = "android")),
        all(target_os = "macos", feature = "wgpu")
    ))]
    #[error("the event loop failed: {0}")]
    EventLoop(#[from] winit::error::EventLoopError),
    #[cfg(any(
        not(any(target_vendor = "apple", target_os = "android")),
        all(target_os = "macos", feature = "wgpu")
    ))]
    #[error("cannot create the window: {0}")]
    Window(#[from] winit::error::OsError),
    #[cfg(any(
        not(any(target_vendor = "apple", target_os = "android")),
        all(target_os = "macos", feature = "wgpu")
    ))]
    #[error(transparent)]
    Wgpu(#[from] aratu_wgpu::Error),
    #[error("the wgpu backend only exists on macOS with the `wgpu` feature of `aratu-shell`")]
    WgpuUnavailable,
    #[cfg(target_os = "android")]
    #[error(transparent)]
    Vulkan(#[from] aratu_vulkan::Error),
    #[cfg(target_vendor = "apple")]
    #[error(transparent)]
    Metal(#[from] aratu_metal::Error),
    #[error("the Metal backend only exists on Apple platforms")]
    MetalUnavailable,
    #[cfg(target_os = "android")]
    #[error("no activity to run in: call `set_activity` before `run`")]
    NoActivity,
    #[cfg(target_os = "android")]
    #[error("the thread that draws stopped")]
    Painter,
}

/// The system clipboard, for plain text; empty where the platform has none yet.
pub mod clipboard {
    pub fn read() -> Option<String> {
        #[cfg(target_vendor = "apple")]
        return aratu_metal::pasteboard::read();
        #[cfg(not(target_vendor = "apple"))]
        None
    }

    pub fn write(text: &str) {
        #[cfg(target_vendor = "apple")]
        aratu_metal::pasteboard::write(text);
        #[cfg(not(target_vendor = "apple"))]
        let _ = text;
    }
}

/// What the platform does for text: the fonts for what the interface font lacks, and the like.
pub fn text_platform() -> aratu_fonts::Platform {
    #[cfg(target_vendor = "apple")]
    return aratu_metal::fonts::PLATFORM;
    #[cfg(target_os = "android")]
    return aratu_android::fonts::PLATFORM;
    #[cfg(not(any(target_vendor = "apple", target_os = "android")))]
    aratu_fonts::Platform {
        installed_fonts: Some(aratu_fonts::installed),
        ..aratu_fonts::Platform::default()
    }
}

/// Decodes an image, made as large as it answers to how large the image is; `None` if it cannot.
pub type ImageDecoder = fn(&[u8], &dyn Fn(u32, u32) -> (u32, u32)) -> Option<aratu_scene::Image>;

/// The platform's own image decoder, for every format but PNG.
pub fn image_decoder() -> Option<ImageDecoder> {
    #[cfg(target_vendor = "apple")]
    return Some(aratu_metal::images::decode);
    #[cfg(target_os = "android")]
    return Some(aratu_android::images::decode);
    #[cfg(not(any(target_vendor = "apple", target_os = "android")))]
    None
}

/// Who sends requests over HTTP: the system, where it has a way that apps share.
pub fn http() -> aratu_net::Sender {
    #[cfg(target_vendor = "apple")]
    return aratu_metal::net::send;
    #[cfg(target_os = "android")]
    return aratu_android::net::send;
    #[cfg(not(any(target_vendor = "apple", target_os = "android")))]
    |_, hear| {
        hear(Err(aratu_net::Error::Unsupported));
        aratu_net::RequestHandle::done()
    }
}

/// Runs until the window closes or `max_frames` is reached; iOS prints the report and exits.
pub fn run(config: Config, app: impl App + 'static) -> Result<Report, Error> {
    #[cfg(target_os = "android")]
    return android::run(config, app);
    #[cfg(all(target_os = "macos", feature = "wgpu"))]
    if config.backend == Backend::Wgpu {
        return desktop::run(config, app);
    }
    #[cfg(target_vendor = "apple")]
    return apple::run(config, app);
    #[cfg(not(any(target_vendor = "apple", target_os = "android")))]
    desktop::run(config, app)
}
