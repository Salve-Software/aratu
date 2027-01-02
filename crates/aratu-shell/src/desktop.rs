//! The shell of the other desktop systems, with winit and wgpu.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use aratu_render::WindowRenderer;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{
    ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, StartCause, Touch, TouchPhase,
    WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as Logical, ModifiersState, NamedKey};
use winit::window::{Theme, Window, WindowId};

use crate::session::{FrameOutcome, Session};
use crate::stats::Report;
use crate::{
    App, AppState, Appearance, Backend, Config, Error, Input, Insets, Key, Modifiers, Pointer,
    View, Waker, chosen_appearance,
};

const WHEEL_LINE: f32 = 40.0;

#[derive(Clone, Copy, Debug)]
struct WakeEvent;

pub(crate) fn run(config: Config, app: impl App) -> Result<Report, Error> {
    let event_loop = EventLoop::with_user_event().build()?;
    let proxy = Mutex::new(event_loop.create_proxy());
    let waker = Waker::new(move || {
        if let Ok(proxy) = proxy.lock() {
            let _ = proxy.send_event(WakeEvent);
        }
    });
    let mut runner = Runner {
        session: Session::new(config, app, waker),
        gfx: None,
        started: false,
        focused: false,
        occluded: false,
        cursor: (0.0, 0.0),
        modifiers: Modifiers::default(),
        wake_at: None,
        chosen_appearance: None,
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
    match backend {
        Backend::Auto | Backend::Wgpu => {
            let renderer = aratu_wgpu::WindowBackend::new(window.clone(), width, height)?;
            Ok(Box::new(renderer))
        }
        Backend::Vulkan => Err(Error::VulkanUnavailable),
        _ => Err(Error::MetalUnavailable),
    }
}

struct WindowGraphics {
    window: Arc<Window>,
    renderer: Box<dyn WindowRenderer>,
}

impl WindowGraphics {
    fn view(&self, config: &Config) -> View {
        let size = self.window.inner_size();
        let scale = self.window.scale_factor() as f32;
        View {
            width: size.width as f32 / scale,
            height: size.height as f32 / scale,
            scale,
            safe_area: Insets::default(),
            bottom_bar: 0.0,
            appearance: config.appearance_in(match self.window.theme() {
                Some(Theme::Dark) => Appearance::Dark,
                _ => Appearance::Light,
            }),
            text_scale: config.text_scale_in(1.0),
            drawn_ahead: [0.0, 0.0],
        }
    }
}

struct Runner<A> {
    session: Session<A>,
    gfx: Option<WindowGraphics>,
    started: bool,
    focused: bool,
    occluded: bool,
    cursor: (f32, f32),
    modifiers: Modifiers,
    wake_at: Option<Instant>,
    chosen_appearance: Option<Appearance>,
    failure: Option<Error>,
}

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

fn typed_text(event: &KeyEvent, modifiers: Modifiers) -> Option<String> {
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

fn touch_input(touch: &Touch, scale: f32) -> Input {
    let x = touch.location.x as f32 / scale;
    let y = touch.location.y as f32 / scale;
    let pointer = Pointer::Touch(touch.id as u32);
    match touch.phase {
        TouchPhase::Started => Input::Down { x, y, pointer },
        TouchPhase::Moved => Input::Move { x, y, pointer },
        TouchPhase::Ended => Input::Up { x, y, pointer },
        TouchPhase::Cancelled => Input::Cancel,
    }
}

impl<A: App> Runner<A> {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<WindowGraphics, Error> {
        let config = self.session.config();
        let in_points = |(width, height)| LogicalSize::new(f64::from(width), f64::from(height));
        let mut attributes = Window::default_attributes()
            .with_title(config.title.clone())
            .with_resizable(config.resizable)
            .with_inner_size(in_points(config.size_to_open_with()));
        if let Some(least) = config.min_size {
            attributes = attributes.with_min_inner_size(in_points(least));
        }
        let window = Arc::new(event_loop.create_window(attributes)?);

        let size = window.inner_size();
        let renderer = create_renderer(config.backend, &window, size.width, size.height)?;
        Ok(WindowGraphics { window, renderer })
    }

    fn dispatch(&mut self, input: Input) {
        let Some(gfx) = &self.gfx else { return };
        let view = gfx.view(self.session.config());
        if self.session.input(view, input, Instant::now()) {
            self.schedule();
        }
        self.apply_requests();
    }

    fn follow_choice_of_appearance(&mut self) {
        let choice = chosen_appearance();
        if std::mem::replace(&mut self.chosen_appearance, choice) == choice {
            return;
        }
        if let Some(gfx) = &self.gfx {
            gfx.window.set_theme(choice.map(|choice| match choice {
                Appearance::Light => Theme::Light,
                Appearance::Dark => Theme::Dark,
            }));
            gfx.window.request_redraw();
        }
        self.dispatch(Input::Resize);
    }

    fn update_app_state(&mut self) {
        self.dispatch(Input::AppState(match (self.occluded, self.focused) {
            (true, _) => AppState::Hidden,
            (false, true) => AppState::Active,
            (false, false) => AppState::Inactive,
        }));
    }

    fn mouse_input(&mut self, state: ElementState, button: MouseButton) {
        let (x, y) = self.cursor;
        let pointer = Pointer::Mouse;
        match (button, state) {
            (MouseButton::Left, ElementState::Pressed) => {
                self.dispatch(Input::Down { x, y, pointer });
            }
            (MouseButton::Left, ElementState::Released) => {
                self.dispatch(Input::Up { x, y, pointer });
            }
            (MouseButton::Back, ElementState::Pressed) => self.dispatch(Input::Back),
            _ => {}
        }
    }

    fn key_pressed(&mut self, event: &KeyEvent) {
        let modifiers = self.modifiers;
        if event.logical_key == Logical::Named(NamedKey::BrowserBack) {
            self.dispatch(Input::Back);
        } else if let Some(text) = typed_text(event, modifiers) {
            self.dispatch(Input::Text(text));
        } else if let Some(key) = key_of(event, modifiers) {
            self.dispatch(Input::Key { key, modifiers });
        }
    }

    fn pinch(&mut self, phase: TouchPhase, scale: f32, turn: f32) {
        let (x, y) = self.cursor;
        self.dispatch(match phase {
            TouchPhase::Started | TouchPhase::Moved => Input::Pinch { x, y, scale, turn },
            TouchPhase::Ended | TouchPhase::Cancelled => Input::PinchEnd,
        });
    }

    fn schedule(&mut self) {
        if let Some(gfx) = &self.gfx {
            gfx.window.request_redraw();
        }
    }

    fn draw(&mut self, event_loop: &ActiveEventLoop) {
        let Some(gfx) = self.gfx.as_mut() else { return };
        let view = gfx.view(self.session.config());
        let step = self.session.frame(gfx.renderer.as_mut(), view, &mut |_| {});
        match step {
            FrameOutcome::Drawn { more: true } | FrameOutcome::Retry => gfx.window.request_redraw(),
            FrameOutcome::Drawn { more: false } | FrameOutcome::Skipped => {}
            FrameOutcome::Finished => event_loop.exit(),
        }
        self.apply_requests();
    }

    fn apply_requests(&mut self) {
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

impl<A: App> ApplicationHandler<WakeEvent> for Runner<A> {
    fn user_event(&mut self, _: &ActiveEventLoop, _: WakeEvent) {
        self.dispatch(Input::Woken);
    }

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        let came = matches!(cause, StartCause::ResumeTimeReached { .. });
        if came && self.wake_at.take_if(|at| *at <= Instant::now()).is_some() {
            self.schedule();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.follow_choice_of_appearance();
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
            self.focused = gfx.window.has_focus();
            let view = gfx.view(self.session.config());
            self.session.start(view);
        }
        gfx.window.request_redraw();
        self.update_app_state();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(gfx) = self.gfx.as_mut() else { return };
        let scale = gfx.window.scale_factor() as f32;

        match event {
            WindowEvent::CloseRequested => {
                self.dispatch(Input::AppState(AppState::Hidden));
                event_loop.exit();
            }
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
            WindowEvent::MouseInput { state, button, .. } => self.mouse_input(state, button),
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers_of(modifiers.state());
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                self.key_pressed(&event);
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
                self.update_app_state();
            }
            WindowEvent::Occluded(occluded) => {
                self.occluded = occluded;
                self.update_app_state();
                if let Some(gfx) = self.gfx.as_mut().filter(|_| occluded) {
                    gfx.renderer.free_memory();
                }
            }
            WindowEvent::PinchGesture { delta, phase, .. } => {
                let grown = 1.0 + delta as f32;
                self.pinch(phase, if grown > 0.0 { grown } else { 1.0 }, 0.0);
            }
            WindowEvent::RotationGesture { delta, phase, .. } => {
                self.pinch(phase, 1.0, -delta.to_radians());
            }
            WindowEvent::Touch(touch) => self.dispatch(touch_input(&touch, scale)),
            _ => {}
        }
    }
}
