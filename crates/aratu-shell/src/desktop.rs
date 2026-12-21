use std::sync::{Arc, Mutex};
use std::time::Instant;

use aratu_render::WindowRenderer;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{
    ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, StartCause, TouchPhase, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as Logical, ModifiersState, NamedKey};
#[cfg(target_vendor = "apple")]
use winit::raw_window_handle::HasWindowHandle;
use winit::window::{Window, WindowId};

use crate::session::{Session, Step};
use crate::stats::Report;
use crate::{App, Backend, Config, Error, Input, Insets, Key, Modifiers, Pointer, View, Waker};

const WHEEL_LINE: f32 = 40.0;

/// The activity the shell runs in. The system starts a new one in the same process when the
/// app is opened again, so the latest replaces the one before.
#[cfg(target_os = "android")]
static ACTIVITY: std::sync::RwLock<Option<crate::AndroidApp>> = std::sync::RwLock::new(None);

#[cfg(target_os = "android")]
pub(crate) fn set_activity(activity: crate::AndroidApp) {
    if let Ok(mut current) = ACTIVITY.write() {
        *current = Some(activity);
    }
}

#[cfg(target_os = "android")]
fn activity() -> Option<crate::AndroidApp> {
    ACTIVITY.read().ok().and_then(|current| current.clone())
}

/// The Android activity's other half: its edges, what the system covers of the window, in pixels,
/// and the field its input method edits.
#[cfg(target_os = "android")]
struct Platform {
    bridge: aratu_android::Bridge,
    edges: Option<[i32; 4]>,
    mirror: crate::mirror::Mirror,
    back: bool,
}

#[cfg(target_os = "android")]
impl Platform {
    /// `None` in an activity other than `AratuActivity`, where the window has what winit offers.
    fn connect(background: aratu_scene::Rgba, waker: Waker) -> Option<Self> {
        let activity = activity()?;
        let bridge = aratu_android::Bridge::connect(&activity, move || waker.wake())?;
        let aratu_scene::Rgba([red, green, blue, _]) = background;
        let brightness = 299 * u32::from(red) + 587 * u32::from(green) + 114 * u32::from(blue);
        bridge.set_dark_icons(brightness > 127_500);
        Some(Self {
            bridge,
            edges: None,
            mirror: crate::mirror::Mirror::default(),
            back: false,
        })
    }

    /// The input method and the field the app shows hold the same: the app's changes go to the
    /// input method, and nothing it already said goes back to it.
    fn follow(&mut self, input: Option<crate::TextInput>) {
        let Some(input) = input else {
            self.mirror.close();
            return self.bridge.stop_editing();
        };
        if let Some(input) = self.mirror.follow(&input) {
            let edit = aratu_android::Edit {
                text: input.state.text.clone(),
                selection: input.state.selection_in_utf16(),
                composing: None,
            };
            self.bridge
                .edit(&edit, input_type(input.keyboard, input.secure));
        }
    }
}

/// `android.text.InputType` for a field: its class, its variation and its flags.
#[cfg(target_os = "android")]
fn input_type(keyboard: crate::Keyboard, secure: bool) -> i32 {
    use crate::Keyboard;

    const TEXT: i32 = 0x1;
    const NUMBER: i32 = 0x2;
    const PHONE: i32 = 0x3;
    const CAPITALIZE_SENTENCES: i32 = 0x4000;
    const CORRECT: i32 = 0x8000;
    const DECIMAL: i32 = 0x2000;
    const URI: i32 = 0x10;
    const EMAIL: i32 = 0x20;
    const PASSWORD: i32 = 0x80;
    const NUMERIC_PASSWORD: i32 = 0x10;
    match (keyboard, secure) {
        (Keyboard::Number, true) => NUMBER | NUMERIC_PASSWORD,
        (_, true) => TEXT | PASSWORD,
        (Keyboard::Text, false) => TEXT | CAPITALIZE_SENTENCES | CORRECT,
        (Keyboard::Number, false) => NUMBER,
        (Keyboard::Decimal, false) => NUMBER | DECIMAL,
        (Keyboard::Phone, false) => PHONE,
        (Keyboard::Email, false) => TEXT | EMAIL,
        (Keyboard::Url, false) => TEXT | URI,
    }
}

/// What a `Waker` sends the event loop from another thread.
#[derive(Clone, Copy, Debug)]
struct Wake;

#[cfg(target_os = "android")]
fn event_loop() -> Result<EventLoop<Wake>, Error> {
    use winit::platform::android::EventLoopBuilderExtAndroid;

    let activity = activity().ok_or(Error::NoActivity)?;
    Ok(EventLoop::with_user_event()
        .with_android_app(activity)
        .build()?)
}

#[cfg(not(target_os = "android"))]
fn event_loop() -> Result<EventLoop<Wake>, Error> {
    Ok(EventLoop::with_user_event().build()?)
}

pub(crate) fn run(config: Config, app: impl App) -> Result<Report, Error> {
    let event_loop = event_loop()?;
    let proxy = Mutex::new(event_loop.create_proxy());
    let waker = Waker::new(move || {
        if let Ok(proxy) = proxy.lock() {
            let _ = proxy.send_event(Wake);
        }
    });
    #[cfg(target_os = "android")]
    let platform = Platform::connect(config.background, waker.clone());
    let mut runner = Runner {
        #[cfg(target_os = "android")]
        platform,
        session: Session::new(config, app, waker),
        gfx: None,
        started: false,
        cursor: (0.0, 0.0),
        touch: None,
        modifiers: Modifiers::default(),
        wake_at: None,
        failure: None,
    };
    event_loop.run_app(&mut runner)?;
    match runner.failure {
        Some(error) => Err(error),
        None => Ok(runner.session.report()),
    }
}

fn create_renderer(
    backend: Backend,
    window: &Arc<Window>,
    width: u32,
    height: u32,
) -> Result<Box<dyn WindowRenderer>, Error> {
    let backend = match backend {
        Backend::Auto if cfg!(target_vendor = "apple") => Backend::Metal,
        Backend::Auto => Backend::Wgpu,
        chosen => chosen,
    };
    if backend == Backend::Wgpu {
        let renderer = aratu_wgpu::WindowBackend::new(window.clone(), width, height)?;
        return Ok(Box::new(renderer));
    }
    create_apple_renderer(window, width, height, backend)
}

#[cfg(target_vendor = "apple")]
fn create_apple_renderer(
    window: &Arc<Window>,
    width: u32,
    height: u32,
    backend: Backend,
) -> Result<Box<dyn WindowRenderer>, Error> {
    let handle = window.window_handle()?.as_raw();
    Ok(match backend {
        Backend::Surface => Box::new(aratu_metal::SurfaceBackend::new(handle, width, height)?),
        Backend::Layers => Box::new(aratu_metal::LayerBackend::new(handle, width, height)?),
        Backend::Adaptive => Box::new(aratu_metal::AdaptiveBackend::new(handle, width, height)?),
        _ => Box::new(aratu_metal::WindowBackend::new(handle, width, height)?),
    })
}

#[cfg(not(target_vendor = "apple"))]
fn create_apple_renderer(
    _: &Arc<Window>,
    _: u32,
    _: u32,
    _: Backend,
) -> Result<Box<dyn WindowRenderer>, Error> {
    Err(Error::MetalUnavailable)
}

/// What paces the frames: the display's vsync when there is one, otherwise the event loop itself.
struct Pacer {
    #[cfg(target_vendor = "apple")]
    clock: Option<aratu_metal::FrameClock>,
}

impl Pacer {
    #[cfg(target_vendor = "apple")]
    fn new(window: &Arc<Window>) -> Self {
        let clock = window.window_handle().ok().and_then(|handle| {
            let window = window.clone();
            aratu_metal::FrameClock::new(handle.as_raw(), move || window.request_redraw())
        });
        Self { clock }
    }

    #[cfg(not(target_vendor = "apple"))]
    fn new(_: &Arc<Window>) -> Self {
        Self {}
    }

    fn ticks(&self) -> bool {
        #[cfg(target_vendor = "apple")]
        return self.clock.is_some();
        #[cfg(not(target_vendor = "apple"))]
        false
    }

    /// Asks for a frame on the next vsync.
    fn schedule(&self, window: &Window) {
        #[cfg(target_vendor = "apple")]
        if let Some(clock) = &self.clock {
            return clock.set_running(true);
        }
        window.request_redraw();
    }

    /// Nobody asked for a frame: the clock stops until the next `schedule`.
    fn rest(&self) {
        #[cfg(target_vendor = "apple")]
        if let Some(clock) = &self.clock {
            clock.set_running(false);
        }
    }
}

struct Gfx {
    window: Arc<Window>,
    renderer: Box<dyn WindowRenderer>,
    pacer: Pacer,
}

impl Gfx {
    /// The window, with `edges` of it, in pixels at the left, top, right and bottom, covered by
    /// the system.
    fn view(&self, edges: Option<[i32; 4]>) -> View {
        let size = self.window.inner_size();
        let scale = self.window.scale_factor() as f32;
        let edges = edges.unwrap_or_else(|| covered(size.width as i32, size.height as i32));
        let [left, top, right, bottom] = edges.map(|pixels| pixels.max(0) as f32 / scale);
        View {
            width: size.width as f32 / scale,
            height: size.height as f32 / scale,
            scale,
            safe_area: Insets {
                top,
                right,
                bottom,
                left,
            },
        }
    }
}

/// What the system bars cover in an activity that does not say: the window, less the rectangle
/// the glue names for content.
#[cfg(target_os = "android")]
fn covered(width: i32, height: i32) -> [i32; 4] {
    activity()
        .map(|activity| activity.content_rect())
        .filter(|rect| rect.right > rect.left && rect.bottom > rect.top)
        .map_or([0; 4], |rect| {
            [
                rect.left,
                rect.top,
                width - rect.right,
                height - rect.bottom,
            ]
        })
}

#[cfg(not(target_os = "android"))]
fn covered(_: i32, _: i32) -> [i32; 4] {
    [0; 4]
}

struct Runner<A> {
    #[cfg(target_os = "android")]
    platform: Option<Platform>,
    session: Session<A>,
    gfx: Option<Gfx>,
    started: bool,
    cursor: (f32, f32),
    touch: Option<u64>,
    modifiers: Modifiers,
    wake_at: Option<Instant>,
    failure: Option<Error>,
}

/// The key a press means to an app, if it means one: named keys, and characters with ⌘ on Apple
/// platforms or Ctrl elsewhere.
fn key_of(event: &KeyEvent, modifiers: Modifiers) -> Option<Key> {
    Some(match &event.logical_key {
        Logical::Named(NamedKey::Backspace) => Key::Backspace,
        Logical::Named(NamedKey::Delete) => Key::Delete,
        Logical::Named(NamedKey::ArrowLeft) => Key::Left,
        Logical::Named(NamedKey::ArrowRight) => Key::Right,
        Logical::Named(NamedKey::ArrowUp) => Key::Up,
        Logical::Named(NamedKey::ArrowDown) => Key::Down,
        Logical::Named(NamedKey::Home) => Key::Home,
        Logical::Named(NamedKey::End) => Key::End,
        Logical::Named(NamedKey::Enter) => Key::Enter,
        Logical::Named(NamedKey::Escape) => Key::Escape,
        Logical::Named(NamedKey::Tab) => Key::Tab,
        Logical::Character(text) if modifiers.command => Key::Character(text.chars().next()?),
        _ => return None,
    })
}

/// The text a press types, unless a shortcut takes it or it is a control character.
fn typed(event: &KeyEvent, modifiers: Modifiers) -> Option<String> {
    let text = event.text.as_ref()?;
    let printable = !modifiers.command && !text.chars().any(char::is_control);
    printable.then(|| text.to_string())
}

fn modifiers_of(state: ModifiersState) -> Modifiers {
    Modifiers {
        shift: state.shift_key(),
        alt: state.alt_key(),
        command: if cfg!(target_vendor = "apple") {
            state.super_key()
        } else {
            state.control_key()
        },
    }
}

impl<A: App> Runner<A> {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<Gfx, Error> {
        let config = self.session.config();
        let (width, height) = config.size;
        let attributes = Window::default_attributes()
            .with_title(config.title.clone())
            .with_inner_size(LogicalSize::new(f64::from(width), f64::from(height)));
        let window = Arc::new(event_loop.create_window(attributes)?);

        let size = window.inner_size();
        let pacer = Pacer::new(&window);
        let backend = match config.backend {
            Backend::Auto if cfg!(target_os = "macos") && pacer.ticks() => Backend::Adaptive,
            Backend::Surface | Backend::Layers | Backend::Adaptive if !pacer.ticks() => {
                Backend::Metal
            }
            chosen => chosen,
        };
        let renderer = create_renderer(backend, &window, size.width, size.height)?;
        Ok(Gfx {
            window,
            renderer,
            pacer,
        })
    }

    /// The edges of the window the platform says the system covers, when it says.
    fn edges(&self) -> Option<[i32; 4]> {
        #[cfg(target_os = "android")]
        return self.platform.as_ref().and_then(|platform| platform.edges);
        #[cfg(not(target_os = "android"))]
        None
    }

    fn dispatch(&mut self, input: Input) {
        let edges = self.edges();
        let Some(gfx) = &self.gfx else { return };
        if self.session.input(gfx.view(edges), input) {
            gfx.pacer.schedule(&gfx.window);
        }
        self.settle();
    }

    fn draw(&mut self, event_loop: &ActiveEventLoop) {
        let edges = self.edges();
        let Some(gfx) = self.gfx.as_mut() else { return };
        let view = gfx.view(edges);
        match self.session.frame(gfx.renderer.as_mut(), view) {
            Step::Drawn { more: true } | Step::Retry => gfx.pacer.schedule(&gfx.window),
            Step::Drawn { more: false } | Step::Skipped => gfx.pacer.rest(),
            Step::Finished => event_loop.exit(),
        }
        self.settle();
    }

    /// Carries out what the app asked during its last call: a later frame and text input.
    fn settle(&mut self) {
        if let Some(at) = self.session.take_frame_at() {
            self.wake_at = Some(self.wake_at.map_or(at, |earlier| earlier.min(at)));
        }
        let back = self.session.take_back();
        #[cfg(target_os = "android")]
        if let (Some(inside), Some(platform)) = (back, &mut self.platform) {
            platform.back = inside;
            platform.bridge.set_goes_back(inside);
        }
        #[cfg(not(target_os = "android"))]
        let _ = back;
        let Some(input) = self.session.take_text_input() else {
            #[cfg(target_os = "android")]
            self.settle_keyboard();
            return;
        };
        #[cfg(target_os = "android")]
        if let Some(platform) = &mut self.platform {
            platform.follow(input);
            return self.settle_keyboard();
        }
        let Some(gfx) = &self.gfx else { return };
        match input.map(|input| input.caret) {
            Some([x, y, width, height]) => {
                gfx.window.set_ime_allowed(true);
                gfx.window.set_ime_cursor_area(
                    LogicalPosition::new(x, y),
                    LogicalSize::new(width, height),
                );
            }
            None => gfx.window.set_ime_allowed(false),
        }
    }

    #[cfg(target_os = "android")]
    fn settle_keyboard(&mut self) {
        let wanted = self.session.take_keyboard();
        if let Some(platform) = self.platform.as_ref().filter(|_| wanted) {
            platform.bridge.show_keyboard();
        }
    }

    /// Goes back in the app, or out of it when nothing in it leads back.
    fn go_back(&mut self) {
        #[cfg(target_os = "android")]
        if let Some(platform) = self.platform.as_ref().filter(|platform| !platform.back) {
            return platform.bridge.leave();
        }
        self.dispatch(Input::Back);
    }

    /// Passes on what the activity heard since the last time.
    #[cfg(target_os = "android")]
    fn hear(&mut self) {
        let events = match &self.platform {
            Some(platform) => platform.bridge.take_events(),
            None => return,
        };
        for event in events {
            let Some(platform) = &mut self.platform else {
                return;
            };
            let input = match event {
                aratu_android::Event::Edges(edges) => {
                    platform.edges = Some(edges);
                    Input::Resize
                }
                aratu_android::Event::Edited(edit) => {
                    let state =
                        crate::EditState::from_utf16(edit.text, edit.selection, edit.composing);
                    platform.mirror.heard(&state);
                    Input::Edit(state)
                }
                aratu_android::Event::Back => Input::Back,
                aratu_android::Event::Submitted => Input::Key {
                    key: Key::Enter,
                    modifiers: Modifiers::default(),
                },
            };
            self.dispatch(input);
        }
    }
}

impl<A: App> ApplicationHandler<Wake> for Runner<A> {
    fn user_event(&mut self, _: &ActiveEventLoop, _: Wake) {
        #[cfg(target_os = "android")]
        self.hear();
        if let Some(gfx) = &self.gfx {
            gfx.pacer.schedule(&gfx.window);
        }
    }

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        if let StartCause::ResumeTimeReached { .. } = cause {
            self.wake_at = None;
            if let Some(gfx) = &self.gfx {
                gfx.pacer.schedule(&gfx.window);
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(match self.wake_at {
            Some(at) => ControlFlow::WaitUntil(at),
            None => ControlFlow::Wait,
        });
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gfx.is_some() {
            return;
        }
        match self.open(event_loop) {
            Ok(gfx) => self.gfx = Some(gfx),
            Err(error) => {
                self.failure = Some(error);
                return event_loop.exit();
            }
        }
        let Some(gfx) = &self.gfx else { return };
        if !self.started {
            self.started = true;
            self.session.start(gfx.view(self.edges()));
        }
        gfx.window.request_redraw();
    }

    /// Android takes the window's surface away with the activity; `resumed` opens another.
    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.gfx = None;
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(gfx) = self.gfx.as_mut() else { return };
        let scale = gfx.window.scale_factor() as f32;

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.draw(event_loop),
            WindowEvent::Resized(size) => {
                gfx.renderer.resize(size.width, size.height);
                gfx.window.request_redraw();
                self.dispatch(Input::Resize);
            }
            WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Occluded(false) => {
                gfx.window.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = (position.x as f32 / scale, position.y as f32 / scale);
                self.cursor = (x, y);
                self.dispatch(Input::Move {
                    x,
                    y,
                    pointer: Pointer::Mouse,
                });
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let (x, y) = self.cursor;
                self.dispatch(match state {
                    ElementState::Pressed => Input::Down {
                        x,
                        y,
                        pointer: Pointer::Mouse,
                    },
                    ElementState::Released => Input::Up {
                        x,
                        y,
                        pointer: Pointer::Mouse,
                    },
                });
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Back,
                ..
            } => self.go_back(),
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers_of(modifiers.state());
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let modifiers = self.modifiers;
                if event.logical_key == Logical::Named(NamedKey::BrowserBack) {
                    self.go_back();
                } else if let Some(text) = typed(&event, modifiers) {
                    self.dispatch(Input::Text(text));
                } else if let Some(key) = key_of(&event, modifiers) {
                    self.dispatch(Input::Key { key, modifiers });
                }
            }
            WindowEvent::Ime(Ime::Commit(text)) => self.dispatch(Input::Text(text)),
            WindowEvent::Ime(Ime::Preedit(text, _)) => self.dispatch(Input::Compose(text)),
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x * WHEEL_LINE, y * WHEEL_LINE),
                    MouseScrollDelta::PixelDelta(delta) => {
                        (delta.x as f32 / scale, delta.y as f32 / scale)
                    }
                };
                let (x, y) = self.cursor;
                self.dispatch(Input::Scroll { x, y, dx, dy });
            }
            WindowEvent::Touch(touch) => {
                let (x, y) = (
                    touch.location.x as f32 / scale,
                    touch.location.y as f32 / scale,
                );
                let pointer = Pointer::Touch;
                match touch.phase {
                    TouchPhase::Started if self.touch.is_none() => {
                        self.touch = Some(touch.id);
                        self.dispatch(Input::Down { x, y, pointer });
                    }
                    TouchPhase::Moved if self.touch == Some(touch.id) => {
                        self.dispatch(Input::Move { x, y, pointer });
                    }
                    TouchPhase::Ended if self.touch == Some(touch.id) => {
                        self.touch = None;
                        self.dispatch(Input::Up { x, y, pointer });
                    }
                    TouchPhase::Cancelled if self.touch == Some(touch.id) => {
                        self.touch = None;
                        self.dispatch(Input::Cancel);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
