//! Windows, input and the frame loop of each platform.

#[cfg(any(target_os = "android", test))]
mod access_ids;
#[cfg(target_os = "android")]
mod android;
mod announcement;
mod appearance;
#[cfg(target_vendor = "apple")]
mod apple;
#[doc(hidden)]
pub mod around;
#[cfg(any(target_os = "android", test))]
mod back_swipe;
mod bars;
pub mod clipboard;
#[cfg(any(
    not(any(target_vendor = "apple", target_os = "android")),
    all(target_os = "macos", feature = "wgpu")
))]
mod desktop;
#[doc(hidden)]
pub mod driver;
#[cfg_attr(
    not(any(target_os = "android", target_os = "ios", test)),
    expect(
        dead_code,
        reason = "only the mobile platforms edit in a field of their own"
    )
)]
mod editor_mirror;
#[cfg(any(target_os = "android", test))]
mod finger_trails;
#[cfg(any(target_os = "android", test))]
mod frame_pacer;
#[cfg(any(target_os = "android", test))]
mod frame_timelines;
mod haptic;
mod input;
mod insets;
#[cfg(any(target_os = "android", test))]
mod keyboard_animation;
#[cfg(any(target_os = "android", test))]
mod keyboard_drag;
#[cfg(any(target_os = "android", test))]
mod late_edits;
mod locale;
mod native;
mod network;
mod preferences;
mod session;
#[doc(hidden)]
pub mod stage;
mod stats;
#[cfg(any(target_os = "android", test))]
mod surroundings;
#[cfg(any(target_vendor = "apple", target_os = "android", test))]
mod tab_bars;
pub mod trace;
#[cfg(any(target_os = "android", test))]
mod view_placement;
#[doc(hidden)]
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
pub mod written;

use std::sync::Arc;
use std::time::{Duration, Instant};

use aratu_scene::{HitArea, Rgba, Scene};

#[cfg(target_os = "android")]
use android::requests::{PassForm, pass_form};
#[cfg(target_os = "ios")]
use apple::ios::{PassForm, pass_form};

#[cfg(all(target_os = "android", feature = "hosted"))]
#[doc(hidden)]
pub use android::open_in_activity;
pub use announcement::{announce, is_screen_reader_on};
#[cfg(feature = "hosted")]
#[doc(hidden)]
pub use appearance::replace_chosen_appearance;
pub use appearance::{Appearance, chosen_appearance, set_appearance};
#[cfg(all(target_os = "ios", feature = "hosted"))]
#[doc(hidden)]
pub use apple::hosted::open_view;
#[doc(hidden)]
#[cfg(target_os = "android")]
pub use aratu_android::{locale as written, on_run};
pub use aratu_fonts::FontFamily;
#[doc(hidden)]
#[cfg(target_vendor = "apple")]
pub use aratu_metal::locale as written;
#[cfg(target_os = "ios")]
pub use aratu_metal::uikit::{PasteButton, PasteLook};
pub use bars::{BarIcons, set_bar_icons, set_bars_hidden};
pub use haptic::{Haptic, haptic};
pub use input::{
    Autofill, BackEdge, BackPreview, Capitalize, EditState, FillableField, FormEvent, Input, Key,
    Keyboard, Modifiers, Pointer, ReturnKey, StyledInput, TextInput, TracePoint,
};
pub use insets::Insets;
pub use locale::{
    LocalTime, Locale, languages_of_user, local_time, locale, time_zone, utc_offset_at,
    watch_clocks,
};
pub use native::{HAS_MATERIALS, NativeView, view_of_material};
pub use network::watch_network;
pub use preferences::Preferences;
pub use stats::{FrameSample, Report};

/// Defines the entry point of an Android app from its `run` function. It is empty on other systems.
#[macro_export]
macro_rules! android_main {
    ($run:expr) => {
        #[cfg(target_os = "android")]
        $crate::on_run!(|| {
            let run = $run;
            if let Err(error) = run() {
                eprintln!("{}: {error}", env!("CARGO_PKG_NAME"));
            }
        });
    };
}

/// The backend that draws the window. `Auto` is `Adaptive` on Apple systems and Android, and `Wgpu`
/// elsewhere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backend {
    #[default]
    Auto,
    Wgpu,
    Metal,
    Surface,
    Vulkan,
    Layers,
    Adaptive,
}

pub struct Config {
    pub title: String,
    pub size: (f32, f32),
    pub resizable: bool,
    /// How small the window may get on a computer, in points, also as it opens. Phones have no use for it.
    pub min_size: Option<(f32, f32)>,
    pub background: Rgba,
    pub dark_background: Option<Rgba>,
    /// The color of texts and icons with none of their own: black or white by the background, if
    /// not set.
    pub text_color: Option<Rgba>,
    pub dark_text_color: Option<Rgba>,
    pub largest_text: f32,
    /// The languages that the app has, as `languages!()` reads them from its `Cargo.toml`. Whoever
    /// uses it gets the first that they read, or else the first one here.
    pub languages: &'static [&'static str],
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
            min_size: None,
            background: Rgba::WHITE,
            dark_background: None,
            text_color: None,
            dark_text_color: None,
            largest_text: 2.0,
            languages: &[],
            font: None,
            max_frames: None,
            on_first_frame: None,
            backend: Backend::Auto,
        }
    }
}

impl Config {
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    pub(crate) fn size_to_open_with(&self) -> (f32, f32) {
        let (width, height) = self.size;
        let (least_width, least_height) = self.min_size.unwrap_or(self.size);
        (width.max(least_width), height.max(least_height))
    }

    /// Returns the background color for an appearance.
    pub fn background_in(&self, appearance: Appearance) -> Rgba {
        match (appearance, self.dark_background) {
            (Appearance::Dark, Some(dark)) => dark,
            _ => self.background,
        }
    }

    /// Returns the color that texts were given for an appearance, if any.
    pub fn text_color_in(&self, appearance: Appearance) -> Option<Rgba> {
        match (appearance, self.dark_background) {
            (Appearance::Dark, Some(_)) => self.dark_text_color,
            _ => self.text_color,
        }
    }

    #[doc(hidden)]
    pub fn text_scale_in(&self, system: f32) -> f32 {
        system.min(self.largest_text)
    }

    #[doc(hidden)]
    pub fn appearance_in(&self, system: Appearance) -> Appearance {
        self.forced_appearance().unwrap_or(system)
    }

    pub(crate) fn forced_appearance(&self) -> Option<Appearance> {
        let only_one = self.dark_background.is_none().then_some(Appearance::Light);
        chosen_appearance().or(only_one)
    }
}

/// Whether the app is active, visible without the focus, or hidden.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AppState {
    Active,
    #[default]
    Inactive,
    Hidden,
}

/// The window. `safe_area` includes the keyboard, and `bottom_bar` is its bottom without it. The
/// backend draws things that are `drawn_ahead` past its edges, before they come in sight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub safe_area: Insets,
    pub bottom_bar: f32,
    pub appearance: Appearance,
    pub text_scale: f32,
    pub drawn_ahead: [f32; 2],
}

/// Wakes the app from any thread, which gets `Input::Woken`.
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

/// The role of an accessibility element. A native view exposes its own elements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Text,
    Header,
    Button,
    Link,
    Tab,
    Image,
    TextField,
    Scroll,
    NativeView(u32),
}

impl Role {
    /// Returns whether it is there to be tapped, as a button, a link and a tab are.
    pub fn takes_taps(self) -> bool {
        matches!(self, Self::Button | Self::Link | Self::Tab)
    }
}

/// An accessibility element. `frame` is left, top, width and height, `row` identifies the item it shows, and
/// `scroller` is what scrolls it, in the same list. `role_name` is for a phone with no word for the role.
#[derive(Clone, Debug, PartialEq)]
pub struct Access {
    pub id: u64,
    pub row: u64,
    pub frame: [f32; 4],
    pub role: Role,
    pub role_name: &'static str,
    pub label: String,
    pub value: String,
    pub hint: String,
    pub field: Option<AccessField>,
    pub scroll: Option<AccessScroll>,
    pub scroller: Option<usize>,
    pub state: AccessState,
    pub actions: Vec<String>,
    pub index: Option<u32>,
    pub column: Option<u32>,
}

/// The state of an accessibility element.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AccessState {
    pub checked: Option<bool>,
    pub disabled: bool,
    pub selected: bool,
    pub adjustable: bool,
}

/// The text field of an accessibility element, with its selection in UTF-16 units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccessField {
    pub selection: Option<[usize; 2]>,
    pub secure: bool,
    pub multiline: bool,
}

/// The scroll position and range of an accessibility element, in points. One that is mirrored begins at
/// the right. A list has `rows` and a grid `columns`, which the `index` and `column` of an element are of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AccessScroll {
    pub horizontal: bool,
    pub is_mirrored: bool,
    pub scrolled: f64,
    pub extent: f64,
    pub can_be_pulled: bool,
    pub rows: Option<u32>,
    pub columns: u32,
}

impl AccessScroll {
    /// Returns whether a step goes forward, which is to the left across one that is mirrored.
    pub fn goes_forward(&self, across: Option<bool>, on: bool) -> bool {
        on != (self.is_mirrored && across == Some(true))
    }

    /// Returns whether it can scroll forward, or backward. Going back at the start is a pull.
    pub fn can_scroll(&self, on: bool) -> bool {
        if on {
            self.scrolled < self.extent
        } else {
            self.scrolled > 0.0 || self.can_be_pulled
        }
    }
}

/// Returns the innermost scroll element that can scroll in a direction, from an element outward.
pub fn scroller_around(
    read: &[Access],
    id: u64,
    across: Option<bool>,
    on: bool,
) -> Option<&Access> {
    let first = read.iter().find(|one| one.id == id);
    let outward = |around: &&Access| around.scroller.map(|at| &read[at]);
    std::iter::successors(first, outward).find(|around| {
        let goes = |scroll: AccessScroll| {
            across.is_none_or(|across| across == scroll.horizontal)
                && scroll.can_scroll(scroll.goes_forward(across, on))
        };
        around.scroll.is_some_and(goes)
    })
}

/// An action requested by an assistive technology.
#[derive(Clone, Debug, PartialEq)]
pub enum AccessAction {
    Activate,
    ScrollBackward,
    ScrollForward,
    ScrollTo(f64),
    Reveal,
    Adjust(bool),
    Perform(usize),
    SetText(String),
    SetFocusRing { color: Rgba, width: f32 },
}

#[derive(Default)]
pub(crate) struct Requests {
    pub(crate) frame: bool,
    pub(crate) frame_at: Option<Instant>,
    pub(crate) text_input: Option<Option<TextInput>>,
    #[cfg(target_vendor = "apple")]
    pub(crate) pass_input: Option<apple::PassInput>,
    #[cfg(any(target_os = "android", target_os = "ios"))]
    pub(crate) form: Option<(PassForm, Vec<FormEvent>)>,
    pub(crate) shows_keyboard: Option<bool>,
    pub(crate) access_changed: bool,
    pub(crate) screen: bool,
    pub(crate) back: Option<bool>,
    pub(crate) followed: Option<Pointer>,
    pub(crate) views: Vec<native::NativeViewChange>,
    pub(crate) config: Option<Config>,
}

pub struct Cx<'a> {
    pub scene: &'a mut Scene,
    pub view: View,
    requests: &'a mut Requests,
    waker: &'a Waker,
    input_time: Option<Instant>,
    seen_at: Option<Instant>,
}

impl Cx<'_> {
    /// Returns when the input being handled happened, which may be a while ago in a busy app.
    pub fn input_time(&self) -> Instant {
        self.input_time.unwrap_or_else(Instant::now)
    }

    /// Returns when what is drawn now will be on the screen, or `None` where nobody tells.
    pub fn seen_at(&self) -> Option<Instant> {
        self.seen_at
    }

    #[doc(hidden)]
    pub fn times(&self) -> stage::Times {
        stage::Times {
            input: self.input_time,
            seen: self.seen_at,
        }
    }

    pub fn request_frame(&mut self) {
        self.requests.frame = true;
    }

    /// Requests a frame at a given time, unless an earlier one was requested.
    pub fn request_frame_at(&mut self, at: Instant) {
        let requested = self.requests.frame_at;
        self.requests.frame_at = Some(requested.map_or(at, |earlier| earlier.min(at)));
    }

    /// Gives every point of a pointer to `App::traced` until it is lifted, as late as a frame allows.
    /// The others give one `Input::Move` for each refresh.
    pub fn follow_closely(&mut self, pointer: Pointer) {
        self.requests.followed = Some(pointer);
    }

    /// Changes the background and the largest text of the config. The rest is read only once.
    pub fn set_config(&mut self, config: Config) {
        self.requests.config = Some(config);
    }

    /// Sets the focused text field, or `None`.
    pub fn set_text_input(&mut self, input: Option<TextInput>) {
        #[cfg(target_vendor = "apple")]
        {
            self.requests.pass_input = Some(apple::PASS_INPUT);
        }
        self.requests.text_input = Some(input);
    }

    /// Tells what happens to the fields that the phone may fill in. A computer fills in nothing.
    pub fn follow_form(&mut self, events: Vec<FormEvent>) {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            let form = &mut self.requests.form;
            let (_, all) = form.get_or_insert((pass_form as PassForm, Vec::new()));
            all.extend(events);
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        drop(events);
    }

    /// Shows the soft keyboard for the focused field again.
    pub fn show_keyboard(&mut self) {
        self.requests.shows_keyboard = Some(true);
    }

    /// Hides the soft keyboard, and the focused field stays the one that is edited.
    pub fn hide_keyboard(&mut self) {
        self.requests.shows_keyboard = Some(false);
    }

    /// Sets whether going back is handled by the app. If not, the system leaves the app.
    pub fn set_can_go_back(&mut self, inside: bool) {
        self.requests.back = Some(inside);
    }

    /// Shows a native view where the scene has one with this number.
    pub fn add_native_view(&mut self, number: u32, view: NativeView) {
        self.requests.views.push((number, Some(view)));
    }

    /// Removes the native view with this number.
    pub fn remove_native_view(&mut self, number: u32) {
        self.requests.views.push((number, None));
    }

    pub fn waker(&self) -> Waker {
        self.waker.clone()
    }

    /// Notifies assistive technologies that the elements changed.
    pub fn access_changed(&mut self) {
        self.requests.access_changed = true;
    }

    /// Notifies assistive technologies that a new screen is shown.
    pub fn screen_changed(&mut self) {
        self.requests.screen = true;
        self.requests.access_changed = true;
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Tick {
    pub frame: u64,
    pub time: Duration,
    pub delta: Duration,
    pub previous: Option<FrameSample>,
}

/// An app, as driven by the shell.
pub trait App {
    fn start(&mut self, cx: &mut Cx);

    fn input(&mut self, cx: &mut Cx, input: Input) {
        let _ = (cx, input);
    }

    /// Called with the points that a pointer went through, if the app follows it closely.
    fn traced(&mut self, cx: &mut Cx, pointer: Pointer, points: &[TracePoint]) {
        let _ = (cx, pointer, points);
    }

    /// Called before each frame. Returning `true` requests another one.
    fn frame(&mut self, cx: &mut Cx, tick: Tick) -> bool {
        let _ = (cx, tick);
        false
    }

    /// Returns the accessibility elements in reading order.
    fn access(&mut self) -> Vec<Access> {
        Vec::new()
    }

    /// Returns the native view at a point, and the point in its coordinates.
    fn native_view_at(&mut self, scene: &Scene, x: f32, y: f32) -> Option<(u32, [f32; 2])> {
        let _ = (scene, x, y);
        None
    }

    /// Returns the glass at a point that answers to a finger, and the point in its coordinates.
    fn glass_at(&mut self, scene: &Scene, x: f32, y: f32) -> Option<(u32, [f32; 2])> {
        let _ = (scene, x, y);
        None
    }

    /// Returns the area where each native view receives touches.
    fn native_view_hit_areas(&mut self, scene: &Scene) -> Vec<(u32, HitArea)> {
        let _ = scene;
        Vec::new()
    }

    /// Returns whether a drag that starts on a native view can move something around it.
    fn can_drag_around(&mut self, view: u32, travel: [f32; 2]) -> bool {
        let _ = (view, travel);
        false
    }

    /// Returns how far above the soft keyboard a finger takes hold of it, in points, or `None` if one
    /// that goes `to` this point does not drag it.
    fn keyboard_reach(&mut self, pointer: Pointer, to: [f32; 2]) -> Option<f32> {
        let _ = (pointer, to);
        None
    }

    /// Returns the color painted under a native view, translucent if the background shows through.
    fn color_under(&mut self, view: u32) -> Rgba {
        let _ = view;
        Rgba::TRANSPARENT
    }

    /// Performs an action for an assistive technology.
    fn access_action(&mut self, cx: &mut Cx, id: u64, action: AccessAction) {
        let _ = (cx, id, action);
    }

    /// Returns the state to keep while the app is in the background.
    fn save_state(&mut self) -> Vec<u8> {
        Vec::new()
    }

    /// Restores the state returned by `save`. Called before `start` if the system ended the app.
    fn restore_state(&mut self, saved: &[u8]) {
        let _ = saved;
    }

    /// Called with each link the app is opened with, before `start` for the first one.
    fn open_link(&mut self, link: &str) {
        let _ = link;
    }

    /// Called before `start`, and as the user sets something else for all apps. A frame follows it.
    fn set_preferences(&mut self, now: Preferences) {
        let _ = now;
    }

    /// Called as the turns of the app on this thread begin, and as they end before those of another app.
    #[cfg(feature = "hosted")]
    fn set_current(&mut self, is_current: bool) {
        let _ = is_current;
    }

    /// Returns whether a drag from a point moves something here, and so nothing that is around the app.
    #[cfg(feature = "hosted")]
    fn takes_drag(&mut self, scene: &Scene, at: [f32; 2], travel: [f32; 2]) -> bool {
        let _ = (scene, at, travel);
        false
    }

    /// Called last, on a system where another app may start on this thread.
    fn end(&mut self, scene: &mut Scene) {
        let _ = scene;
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
    #[cfg(target_os = "android")]
    #[error("the surfaces of the window failed: {0}")]
    Surfaces(#[from] std::io::Error),
    #[cfg(not(target_os = "android"))]
    #[error("the Vulkan backend only exists on Android")]
    VulkanUnavailable,
    #[cfg(target_vendor = "apple")]
    #[error(transparent)]
    Metal(#[from] aratu_metal::Error),
    #[error("the Metal backend only exists on Apple platforms")]
    MetalUnavailable,
    #[cfg(target_os = "android")]
    #[error("no activity to run in: an `AratuDelegate` runs the app of its activity")]
    NoActivity,
    #[cfg(target_os = "android")]
    #[error("the thread that draws stopped")]
    Painter,
}

/// Returns the text functions of the platform.
pub fn text_platform() -> aratu_fonts::Platform {
    #[cfg(target_vendor = "apple")]
    return aratu_metal::fonts::PLATFORM;
    #[cfg(target_os = "android")]
    return aratu_android::fonts::PLATFORM;
    #[cfg(not(any(target_vendor = "apple", target_os = "android")))]
    aratu_fonts::Platform {
        installed_fonts: Some(aratu_fonts::installed),
        has_whole_pixel_rows: true,
        ..aratu_fonts::Platform::default()
    }
}

/// Decodes an image. The second argument maps its original size to the size to decode it to.
pub type ImageDecoder = fn(&[u8], &dyn Fn(u32, u32) -> (u32, u32)) -> Option<aratu_scene::Image>;

/// Returns the image decoder of the platform, if it has one.
pub fn image_decoder() -> Option<ImageDecoder> {
    #[cfg(target_vendor = "apple")]
    return Some(aratu_metal::images::decode);
    #[cfg(target_os = "android")]
    return Some(aratu_android::images::decode);
    #[cfg(not(any(target_vendor = "apple", target_os = "android")))]
    None
}

/// Encodes an image, with a quality from 0 to 100.
pub type ImageEncoder = fn(&aratu_scene::Image, u8) -> Option<Vec<u8>>;

/// The formats that the platform writes images in.
#[derive(Clone, Copy, Debug, Default)]
pub struct ImageEncoders {
    pub jpeg: Option<ImageEncoder>,
    pub heic: Option<ImageEncoder>,
}

/// Returns the image encoders of the platform.
pub fn image_encoders() -> ImageEncoders {
    #[cfg(target_vendor = "apple")]
    return ImageEncoders {
        jpeg: Some(aratu_metal::image_files::encode_jpeg),
        heic: Some(aratu_metal::image_files::encode_heic),
    };
    #[cfg(target_os = "android")]
    return ImageEncoders {
        jpeg: Some(aratu_android::images::encode_jpeg),
        heic: None,
    };
    #[cfg(not(any(target_vendor = "apple", target_os = "android")))]
    ImageEncoders::default()
}

/// Moves the pixels of an image to where the system's compositor and the GPU read them, if there is
/// such a place here.
pub fn share_image(image: aratu_scene::Image) -> aratu_scene::Image {
    #[cfg(target_vendor = "apple")]
    return aratu_metal::share_image(image);
    #[cfg(not(target_vendor = "apple"))]
    image
}

/// Makes an image of premultiplied RGBA rows where `share_image` would put it, if there is such a
/// place here.
pub fn share_pixels(width: u32, height: u32, pixels: &[u8]) -> Option<aratu_scene::Image> {
    #[cfg(target_vendor = "apple")]
    return aratu_metal::share_pixels(width, height, pixels);
    #[cfg(not(target_vendor = "apple"))]
    {
        let _ = (width, height, pixels);
        None
    }
}

/// Returns whether the system draws the shapes of layers now, for which the app then paints no picture.
pub fn draws_shapes() -> bool {
    #[cfg(target_vendor = "apple")]
    return aratu_metal::draws_shapes();
    #[cfg(not(target_vendor = "apple"))]
    false
}

/// Returns the function that sends HTTP requests on this platform.
pub fn http() -> aratu_net::Sender {
    #[cfg(target_vendor = "apple")]
    return aratu_metal::net::send;
    #[cfg(target_os = "android")]
    return aratu_android::net::send;
    #[cfg(not(any(target_vendor = "apple", target_os = "android")))]
    |_, receiver| {
        receiver.end(Err(aratu_net::Error::Unsupported));
        aratu_net::RequestHandle::done()
    }
}

/// Returns the function that opens WebSockets on this platform.
pub fn websocket() -> aratu_net::websocket::Connector {
    #[cfg(target_vendor = "apple")]
    return aratu_metal::net::websocket::connect;
    #[cfg(target_os = "android")]
    return aratu_android::net::websocket::connect;
    #[cfg(not(any(target_vendor = "apple", target_os = "android")))]
    |_, listener| {
        struct Closed;
        impl aratu_net::websocket::Socket for Closed {
            fn send(&self, _: aratu_net::websocket::Message) {}
        }
        listener.closed(Err(aratu_net::Error::Unsupported));
        Box::new(Closed)
    }
}

/// Runs the app until its window closes or `max_frames` is reached.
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
