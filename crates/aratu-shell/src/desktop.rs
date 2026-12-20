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
    let mut runner = Runner {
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
    fn view(&self) -> View {
        let size = self.window.inner_size();
        let scale = self.window.scale_factor() as f32;
        View {
            width: size.width as f32 / scale,
            height: size.height as f32 / scale,
            scale,
            safe_area: safe_area(size.width, size.height, scale),
        }
    }
}

/// What the system bars cover: the window, less the rectangle the activity says is for content.
#[cfg(target_os = "android")]
fn safe_area(width: u32, height: u32, scale: f32) -> Insets {
    let content = activity().map(|activity| activity.content_rect());
    let Some(content) = content.filter(|rect| rect.right > rect.left && rect.bottom > rect.top)
    else {
        return Insets::default();
    };
    let points = |pixels: i32| pixels.max(0) as f32 / scale;
    Insets {
        top: points(content.top),
        right: points(width as i32 - content.right),
        bottom: points(height as i32 - content.bottom),
        left: points(content.left),
    }
}

#[cfg(not(target_os = "android"))]
fn safe_area(_: u32, _: u32, _: f32) -> Insets {
    Insets::default()
}

struct Runner<A> {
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

    fn dispatch(&mut self, input: Input) {
        let Some(gfx) = &self.gfx else { return };
        if self.session.input(gfx.view(), input) {
            gfx.pacer.schedule(&gfx.window);
        }
        self.settle();
    }

    fn draw(&mut self, event_loop: &ActiveEventLoop) {
        let Some(gfx) = self.gfx.as_mut() else { return };
        let view = gfx.view();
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
        let (Some(caret), Some(gfx)) = (self.session.take_text_input(), &self.gfx) else {
            return;
        };
        match caret {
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
}

impl<A: App> ApplicationHandler<Wake> for Runner<A> {
    fn user_event(&mut self, _: &ActiveEventLoop, _: Wake) {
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
            self.session.start(gfx.view());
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
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers_of(modifiers.state());
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let modifiers = self.modifiers;
                if let Some(text) = typed(&event, modifiers) {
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
                    TouchPhase::Ended | TouchPhase::Cancelled if self.touch == Some(touch.id) => {
                        self.touch = None;
                        self.dispatch(Input::Up { x, y, pointer });
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
