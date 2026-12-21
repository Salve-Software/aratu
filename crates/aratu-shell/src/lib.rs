//! Platform shell: window, input and the decision of when to draw a frame.

#[cfg(target_os = "android")]
mod android;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
mod desktop;
#[cfg(target_os = "ios")]
mod ios;
#[cfg_attr(
    not(any(target_os = "android", target_os = "ios", test)),
    expect(
        dead_code,
        reason = "only the mobile platforms edit in a field of their own"
    )
)]
mod mirror;
mod session;
mod stats;

use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use aratu_scene::{Rgba, Scene};

#[cfg(target_os = "android")]
pub use aratu_android::AndroidApp;
pub use stats::{FrameSample, Report};

/// Gives the shell the activity it runs in; an Android entry point calls it before `run`.
#[cfg(target_os = "android")]
pub fn set_activity(activity: AndroidApp) {
    android::set_activity(activity);
}

/// Which backend draws the window. `Auto` is `Adaptive` on macOS and iOS, `Wgpu` elsewhere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backend {
    #[default]
    Auto,
    Wgpu,
    /// Metal presenting through `CAMetalLayer`.
    Metal,
    /// Metal drawing into an `IOSurface` and presenting through a plain `CALayer` (ADR-0009).
    Surface,
    /// One `CALayer` per quad and per glyph, drawn by the system compositor (ADR-0009).
    Layers,
    /// `Layers` while the scene is small and calm, `Surface` when it grows or gets busy.
    Adaptive,
}

pub struct Config {
    pub title: String,
    pub size: (f32, f32),
    pub background: Rgba,
    pub max_frames: Option<u64>,
    pub on_first_frame: Option<fn()>,
    pub backend: Backend,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            title: "Aratu".into(),
            size: (1200.0, 800.0),
            background: Rgba::WHITE,
            max_frames: None,
            on_first_frame: None,
            backend: Backend::Auto,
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    /// What system UI covers at each edge: status bar, home indicator, sensor housing.
    pub safe_area: Insets,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    Mouse,
    Touch,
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
    /// The system took the pointer that is down for itself: it neither lifts nor taps.
    Cancel,
    /// The user goes back, by the system's gesture or button.
    Back,
    /// A wheel or trackpad scroll at the pointer: the content should move by `dx` and `dy`.
    Scroll {
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
    },
    Resize,
    /// A key went down, or repeats while held.
    Key {
        key: Key,
        modifiers: Modifiers,
    },
    /// Text to put where the cursor is: typed, or committed by an input method.
    Text(String),
    /// What an input method is composing, shown at the cursor until it commits; empty when it
    /// stops.
    Compose(String),
    /// What the field holds now, from an input method that keeps the text itself, as on Android.
    Edit(EditState),
}

/// What a text field holds while it is edited: its text, its selection from `anchor` to
/// `cursor`, and the part an input method is still composing, in bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditState {
    pub text: String,
    pub anchor: usize,
    pub cursor: usize,
    pub composing: Option<Range<usize>>,
}

/// The kind of text a field takes: which keys the soft keyboard shows, and whether it
/// capitalizes and corrects.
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

/// A field that takes text: the rectangles of its caret and of its text in the window, in
/// points, the size of its font, what it holds, the keyboard it wants and whether it hides
/// what is typed.
#[derive(Clone, Debug, PartialEq)]
pub struct TextInput {
    pub caret: [f32; 4],
    pub frame: [f32; 4],
    pub size: f32,
    pub state: EditState,
    pub keyboard: Keyboard,
    pub secure: bool,
}

/// Asks the shell for a frame from any thread, when work done elsewhere has finished.
#[derive(Clone)]
pub struct Waker(Arc<dyn Fn() + Send + Sync>);

impl Waker {
    pub(crate) fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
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

/// What an element is to an assistive technology.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Text,
    Header,
    Button,
    Image,
    TextField,
}

/// An element as an assistive technology reads it: where it is in the window, in points, what
/// it is, its name and, for a field, its text. `id` names it when it is activated.
#[derive(Clone, Debug, PartialEq)]
pub struct Access {
    pub id: u64,
    pub frame: [f32; 4],
    pub role: Role,
    pub label: String,
    pub value: String,
}

/// What the app asked of the shell during one call: a frame now, a frame later, the field that
/// takes text, if any, the keyboard for it, and whether what it exposes to assistive
/// technologies changed.
#[derive(Debug, Default)]
pub(crate) struct Wants {
    pub(crate) frame: bool,
    pub(crate) frame_at: Option<Instant>,
    pub(crate) text_input: Option<Option<TextInput>>,
    pub(crate) keyboard: bool,
    pub(crate) access_changed: bool,
    pub(crate) back: Option<bool>,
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

    /// A frame no earlier than `at`, for something that changes with time, such as a blinking
    /// caret; the earliest of several asks wins.
    pub fn request_frame_at(&mut self, at: Instant) {
        let wants = &mut self.wants;
        wants.frame_at = Some(wants.frame_at.map_or(at, |earlier| earlier.min(at)));
    }

    /// `Some` while a field of the app takes text, again whenever its caret or what it holds
    /// changes; `None` when it stops.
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

    pub fn waker(&self) -> Waker {
        self.waker.clone()
    }

    /// What `App::access` returns changed: an assistive technology reads it again.
    pub fn access_changed(&mut self) {
        self.wants.access_changed = true;
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Tick {
    pub frame: u64,
    pub time: Duration,
    pub delta: Duration,
    /// The CPU work of the frame before this one, from its update to its presentation.
    pub work: Duration,
    /// The preceding frame's stages when collecting a bounded run.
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

    /// The elements an assistive technology may read, in reading order.
    fn access(&mut self) -> Vec<Access> {
        Vec::new()
    }

    /// An assistive technology activated the element `id`, as a tap would.
    fn activate(&mut self, cx: &mut Cx, id: u64) {
        let _ = (cx, id);
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    #[error("the event loop failed: {0}")]
    EventLoop(#[from] winit::error::EventLoopError),
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    #[error("cannot create the window: {0}")]
    Window(#[from] winit::error::OsError),
    #[cfg(not(target_os = "ios"))]
    #[error(transparent)]
    Wgpu(#[from] aratu_wgpu::Error),
    #[cfg(target_vendor = "apple")]
    #[error(transparent)]
    Metal(#[from] aratu_metal::Error),
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    #[error("the window has no native handle: {0}")]
    Handle(#[from] winit::raw_window_handle::HandleError),
    #[error("the Metal backend only exists on Apple platforms")]
    MetalUnavailable,
    #[cfg(target_os = "android")]
    #[error("no activity to run in: call `set_activity` before `run`")]
    NoActivity,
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

/// The platform's own font fallback, where the shell can ask it: the files of the installed fonts
/// that draw a text the system font does not.
pub fn font_locator() -> Option<fn(&str) -> Vec<std::path::PathBuf>> {
    #[cfg(target_vendor = "apple")]
    return Some(aratu_metal::fonts::covering);
    #[cfg(not(target_vendor = "apple"))]
    None
}

/// Draws a color glyph from a font file, its face, its glyph and its size in pixels.
pub type ColorGlyphRasterizer =
    fn(&std::path::Path, u32, u16, f32) -> Option<(aratu_scene::Image, [i32; 2])>;

/// The platform's own rasterizer for color glyphs, which reads formats only it knows, as the
/// emoji of iOS.
pub fn color_glyph_rasterizer() -> Option<ColorGlyphRasterizer> {
    #[cfg(target_vendor = "apple")]
    return Some(aratu_metal::fonts::draw_color_glyph);
    #[cfg(not(target_vendor = "apple"))]
    None
}

/// Runs until the window closes or `max_frames` is reached.
///
/// On iOS it does not return: at `max_frames` it prints the report as one line of JSON and exits.
pub fn run(config: Config, app: impl App + 'static) -> Result<Report, Error> {
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    return desktop::run(config, app);
    #[cfg(target_os = "android")]
    return android::run(config, app);
    #[cfg(target_os = "ios")]
    ios::run(config, app)
}
