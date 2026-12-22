use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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
use winit::window::{Theme, Window, WindowId};

use crate::session::{Session, Step};
use crate::stats::Report;
use crate::{
    App, Appearance, Backend, Config, Error, Input, Insets, Key, Life, Modifiers, Pointer, View,
    Waker,
};

const WHEEL_LINE: f32 = 40.0;

/// What a `Waker` sends the event loop from another thread.
#[derive(Clone, Copy, Debug)]
struct Wake;

pub(crate) fn run(config: Config, app: impl App) -> Result<Report, Error> {
    let event_loop = EventLoop::with_user_event().build()?;
    let proxy = Mutex::new(event_loop.create_proxy());
    let waker = Waker::new(move || {
        if let Ok(proxy) = proxy.lock() {
            let _ = proxy.send_event(Wake);
        }
    });
    let mut runner = Runner {
        waker: waker.clone(),
        session: Session::new(config, app, waker),
        gfx: None,
        started: false,
        focused: true,
        occluded: false,
        cursor: (0.0, 0.0),
        modifiers: Modifiers::default(),
        wake_at: None,
        owed_at: None,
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
    match backend {
        Backend::Wgpu => create_wgpu_renderer(window, width, height),
        backend => create_apple_renderer(window, width, height, backend),
    }
}

#[cfg(any(not(target_vendor = "apple"), feature = "wgpu"))]
fn create_wgpu_renderer(
    window: &Arc<Window>,
    width: u32,
    height: u32,
) -> Result<Box<dyn WindowRenderer>, Error> {
    let renderer = aratu_wgpu::WindowBackend::new(window.clone(), width, height)?;
    Ok(Box::new(renderer))
}

#[cfg(all(target_vendor = "apple", not(feature = "wgpu")))]
fn create_wgpu_renderer(_: &Arc<Window>, _: u32, _: u32) -> Result<Box<dyn WindowRenderer>, Error> {
    Err(Error::WgpuUnavailable)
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

/// What a reader is told of each element, but scroll elements, which it moves through.
#[cfg(target_os = "macos")]
fn reader_nodes(read: Vec<crate::Access>) -> Vec<aratu_metal::appkit::AccessNode> {
    use aratu_metal::appkit::{AccessNode, Kind};

    let shown = read.into_iter().filter(|access| access.scroll.is_none());
    shown
        .map(|access| {
            let state = access.state;
            let kind = match access.role {
                crate::Role::TextField => Kind::Field,
                _ if state.steps => Kind::Slider,
                _ if state.checked.is_some() => Kind::Toggle,
                crate::Role::Button => Kind::Button,
                crate::Role::Header => Kind::Header,
                crate::Role::Image => Kind::Image,
                crate::Role::Text | crate::Role::Scroll => Kind::Text,
            };
            AccessNode {
                id: access.id,
                frame: access.frame,
                kind,
                label: access.label,
                value: access.value,
                enabled: !state.off,
                selected: state.picked,
                on: state.checked,
            }
        })
        .collect()
}

/// What paces the frames: the display's vsync when there is one, otherwise the event loop itself.
struct Pacer {
    #[cfg(target_vendor = "apple")]
    clock: Option<aratu_metal::FrameClock>,
    #[cfg(target_vendor = "apple")]
    drawn_at: Option<Instant>,
}

impl Pacer {
    #[cfg(target_vendor = "apple")]
    fn new(window: &Arc<Window>) -> Self {
        let clock = window.window_handle().ok().and_then(|handle| {
            let window = window.clone();
            aratu_metal::FrameClock::new(handle.as_raw(), move || window.request_redraw())
        });
        Self {
            clock,
            drawn_at: None,
        }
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

    fn note_frame(&mut self) {
        #[cfg(target_vendor = "apple")]
        {
            self.drawn_at = Some(Instant::now());
        }
    }

    /// Asks for a frame, on the next vsync or by itself; returns how long to wait before asking.
    fn schedule(&self, window: &Window) -> Option<Duration> {
        #[cfg(target_vendor = "apple")]
        if let (Some(clock), Some(drawn)) = (&self.clock, self.drawn_at) {
            match clock.wait_after(drawn) {
                None => {
                    clock.set_running(true);
                    return None;
                }
                Some(Duration::ZERO) => {}
                wait => return wait,
            }
        }
        window.request_redraw();
        None
    }

    /// Has the clock tick for frames that follow one another; returns when to ask if it is slow to.
    fn go_on(&self, window: &Window) -> Option<Duration> {
        #[cfg(target_vendor = "apple")]
        if let Some(clock) = &self.clock {
            clock.set_running(true);
            return clock.wait_after(Instant::now());
        }
        window.request_redraw();
        None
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
    #[cfg(target_os = "macos")]
    access: Option<aratu_metal::appkit::WindowAccess>,
}

impl Gfx {
    fn view(&self, config: &Config) -> View {
        let size = self.window.inner_size();
        let scale = self.window.scale_factor() as f32;
        View {
            width: size.width as f32 / scale,
            height: size.height as f32 / scale,
            scale,
            safe_area: Insets::default(),
            appearance: config.appearance_in(match self.window.theme() {
                Some(Theme::Dark) => Appearance::Dark,
                _ => Appearance::Light,
            }),
            text_scale: config.text_scale_in(1.0),
        }
    }
}

struct Runner<A> {
    #[cfg_attr(
        not(target_os = "macos"),
        expect(dead_code, reason = "only macOS readers wake the loop")
    )]
    waker: Waker,
    session: Session<A>,
    gfx: Option<Gfx>,
    started: bool,
    focused: bool,
    occluded: bool,
    cursor: (f32, f32),
    modifiers: Modifiers,
    wake_at: Option<Instant>,
    owed_at: Option<Instant>,
    failure: Option<Error>,
}

/// What a press means to an app: a named key, or a character with the platform's command key.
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
            .with_resizable(config.resizable)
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
        #[cfg(target_os = "macos")]
        let access = {
            let waker = self.waker.clone();
            let handle = window.window_handle()?.as_raw();
            aratu_metal::appkit::WindowAccess::attach(handle, Box::new(move || waker.wake()))
        };
        Ok(Gfx {
            window,
            renderer,
            pacer,
            #[cfg(target_os = "macos")]
            access,
        })
    }

    fn dispatch(&mut self, input: Input) {
        let Some(gfx) = &self.gfx else { return };
        let view = gfx.view(self.session.config());
        if self.session.input(view, input) {
            self.schedule();
        }
        self.settle();
    }

    /// Tells the app where it stands, from whether its window has the keys and can be seen.
    fn live(&mut self) {
        self.dispatch(Input::Life(match (self.occluded, self.focused) {
            (true, _) => Life::Hidden,
            (false, true) => Life::Active,
            (false, false) => Life::Inactive,
        }));
    }

    /// Tells what a trackpad enlarged by `scale` or turned under the cursor since it last did.
    fn spread(&mut self, phase: TouchPhase, scale: f32, turn: f32) {
        let (x, y) = self.cursor;
        self.dispatch(match phase {
            TouchPhase::Started | TouchPhase::Moved => Input::Pinch { x, y, scale, turn },
            TouchPhase::Ended | TouchPhase::Cancelled => Input::PinchEnd,
        });
    }

    fn schedule(&mut self) {
        let Some(gfx) = &self.gfx else { return };
        let wait = gfx.pacer.schedule(&gfx.window);
        self.owe(wait);
    }

    fn owe(&mut self, wait: Option<Duration>) {
        let at = wait.map(|wait| Instant::now() + wait);
        self.owed_at = [self.owed_at, at].into_iter().flatten().min();
    }

    fn draw(&mut self, event_loop: &ActiveEventLoop) {
        let Some(gfx) = self.gfx.as_mut() else { return };
        let view = gfx.view(self.session.config());
        let step = self.session.frame(gfx.renderer.as_mut(), view);
        gfx.pacer.note_frame();
        self.owed_at = None;
        match step {
            Step::Drawn { more: true } | Step::Retry => {
                let wait = gfx.pacer.go_on(&gfx.window);
                self.owe(wait);
            }
            Step::Drawn { more: false } | Step::Skipped => gfx.pacer.rest(),
            Step::Finished => event_loop.exit(),
        }
        #[cfg(target_os = "macos")]
        self.tell_readers();
        self.settle();
    }

    /// Does what readers asked, and tells them what is shown once one has asked.
    #[cfg(target_os = "macos")]
    fn tell_readers(&mut self) {
        use aratu_metal::appkit::Asked;

        let Some(gfx) = &self.gfx else { return };
        let Some(access) = &gfx.access else { return };
        let view = gfx.view(self.session.config());
        let mut wants = false;
        for asked in access.take_asked() {
            let (id, action) = match asked {
                Asked::Press(id) => (id, crate::AccessAction::Activate),
                Asked::Step(id, up) => (id, crate::AccessAction::Step(up)),
            };
            wants |= self.session.assist(view, id, action);
        }
        if access.wants_news() {
            access.show(reader_nodes(self.session.access()));
        }
        if wants {
            self.schedule();
        }
    }

    /// Carries out what the app asked during its last call: a later frame and text input.
    fn settle(&mut self) {
        if let Some(at) = self.session.take_frame_at() {
            self.wake_at = Some(self.wake_at.map_or(at, |earlier| earlier.min(at)));
        }
        let Some(input) = self.session.take_text_input() else {
            return;
        };
        let Some(gfx) = &self.gfx else { return };
        let writes = input.filter(|input| !input.read_only);
        match writes.map(|input| input.caret) {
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
        self.schedule();
    }

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        if let StartCause::ResumeTimeReached { .. } = cause {
            let due = |at: &mut Instant| *at <= Instant::now();
            let (woken, owed) = (self.wake_at.take_if(due), self.owed_at.take_if(due));
            if woken.or(owed).is_some() {
                self.schedule();
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let next = [self.wake_at, self.owed_at].into_iter().flatten().min();
        event_loop.set_control_flow(match next {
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
            let view = gfx.view(self.session.config());
            self.session.start(view);
        }
        gfx.window.request_redraw();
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
            WindowEvent::ThemeChanged(_) => {
                gfx.window.request_redraw();
                self.dispatch(Input::Resize);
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
            } => self.dispatch(Input::Back),
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers_of(modifiers.state());
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let modifiers = self.modifiers;
                if event.logical_key == Logical::Named(NamedKey::BrowserBack) {
                    self.dispatch(Input::Back);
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
            WindowEvent::Focused(focused) => {
                self.focused = focused;
                self.live();
            }
            WindowEvent::Occluded(occluded) => {
                self.occluded = occluded;
                self.live();
                if let Some(gfx) = self.gfx.as_mut().filter(|_| occluded) {
                    gfx.renderer.release();
                }
            }
            WindowEvent::PinchGesture { delta, phase, .. } => {
                let grown = 1.0 + delta as f32;
                self.spread(phase, if grown > 0.0 { grown } else { 1.0 }, 0.0);
            }
            WindowEvent::RotationGesture { delta, phase, .. } => {
                self.spread(phase, 1.0, -delta.to_radians());
            }
            WindowEvent::Touch(touch) => {
                let (x, y) = (
                    touch.location.x as f32 / scale,
                    touch.location.y as f32 / scale,
                );
                let pointer = Pointer::Touch(touch.id as u32);
                self.dispatch(match touch.phase {
                    TouchPhase::Started => Input::Down { x, y, pointer },
                    TouchPhase::Moved => Input::Move { x, y, pointer },
                    TouchPhase::Ended => Input::Up { x, y, pointer },
                    TouchPhase::Cancelled => Input::Cancel,
                });
            }
            _ => {}
        }
    }
}
