//! Platform shell: window, input and the decision of when to draw a frame.

mod stats;

use std::sync::Arc;
use std::time::{Duration, Instant};

use aratu_render::{FrameStart, WindowRenderer};
use aratu_scene::{Rgba, Scene};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::raw_window_handle::HasWindowHandle;
use winit::window::{Window, WindowId};

pub use stats::{FrameSample, Report};

const WHEEL_LINE: f32 = 40.0;

/// Which backend draws the window. `Auto` is `Adaptive` on macOS, `Metal` on iOS, `Wgpu` elsewhere.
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub width: f32,
    pub height: f32,
    pub scale: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    Mouse,
    Touch,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    Down { x: f32, y: f32, pointer: Pointer },
    Move { x: f32, y: f32, pointer: Pointer },
    Up { x: f32, y: f32, pointer: Pointer },
    Scroll { dx: f32, dy: f32 },
    Resize,
}

pub struct Cx<'a> {
    pub scene: &'a mut Scene,
    pub view: View,
    wants_frame: &'a mut bool,
}

impl Cx<'_> {
    pub fn request_frame(&mut self) {
        *self.wants_frame = true;
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Tick {
    pub frame: u64,
    pub time: Duration,
    pub delta: Duration,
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
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the event loop failed: {0}")]
    EventLoop(#[from] winit::error::EventLoopError),
    #[error("cannot create the window: {0}")]
    Window(#[from] winit::error::OsError),
    #[error(transparent)]
    Wgpu(#[from] aratu_wgpu::Error),
    #[cfg(target_vendor = "apple")]
    #[error(transparent)]
    Metal(#[from] aratu_metal::Error),
    #[error("the window has no native handle: {0}")]
    Handle(#[from] winit::raw_window_handle::HandleError),
    #[error("the Metal backend only exists on Apple platforms")]
    MetalUnavailable,
}

/// Runs until the window closes or `max_frames` is reached; on iOS it does not return.
pub fn run(config: Config, app: impl App) -> Result<Report, Error> {
    let event_loop = EventLoop::new()?;
    let mut runner = Runner {
        config,
        app,
        scene: Scene::new(),
        gfx: None,
        started: false,
        wants_frame: false,
        cursor: (0.0, 0.0),
        touch: None,
        epoch: None,
        last_frame: None,
        frames: 0,
        samples: Vec::new(),
        failure: None,
    };
    event_loop.run_app(&mut runner)?;
    match runner.failure {
        Some(error) => Err(error),
        None => Ok(Report::new(&runner.samples)),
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
        }
    }
}

struct Runner<A> {
    config: Config,
    app: A,
    scene: Scene,
    gfx: Option<Gfx>,
    started: bool,
    wants_frame: bool,
    cursor: (f32, f32),
    touch: Option<u64>,
    epoch: Option<Instant>,
    last_frame: Option<Instant>,
    frames: u64,
    samples: Vec<FrameSample>,
    failure: Option<Error>,
}

impl<A: App> Runner<A> {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<Gfx, Error> {
        let (width, height) = self.config.size;
        let attributes = Window::default_attributes()
            .with_title(self.config.title.clone())
            .with_inner_size(LogicalSize::new(f64::from(width), f64::from(height)));
        let window = Arc::new(event_loop.create_window(attributes)?);

        let size = window.inner_size();
        let pacer = Pacer::new(&window);
        let backend = match self.config.backend {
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
        let mut cx = Cx {
            scene: &mut self.scene,
            view: gfx.view(),
            wants_frame: &mut self.wants_frame,
        };
        self.app.input(&mut cx, input);
        if self.wants_frame || self.scene.is_dirty() {
            gfx.pacer.schedule(&gfx.window);
        }
    }

    fn draw(&mut self, event_loop: &ActiveEventLoop) {
        let Some(gfx) = self.gfx.as_mut() else { return };

        let before_acquire = Instant::now();
        match gfx.renderer.begin() {
            FrameStart::Ready => {}
            FrameStart::Retry => return gfx.pacer.schedule(&gfx.window),
            FrameStart::Skip => return gfx.pacer.rest(),
        }

        let start = Instant::now();
        let tick = Tick {
            frame: self.frames,
            time: start - *self.epoch.get_or_insert(start),
            delta: self.last_frame.map_or(Duration::ZERO, |last| start - last),
        };
        self.last_frame = Some(start);

        self.wants_frame = false;
        let view = gfx.view();
        let mut cx = Cx {
            scene: &mut self.scene,
            view,
            wants_frame: &mut self.wants_frame,
        };
        let animating = self.app.frame(&mut cx, tick);
        let updated = Instant::now();

        let sync = gfx.renderer.sync(&mut self.scene, view.scale);
        let uploaded = Instant::now();

        let draw_calls = gfx.renderer.render(self.config.background);
        let encoded = Instant::now();

        gfx.renderer.present();
        let presented = Instant::now();

        if self.frames == 0
            && let Some(announce) = self.config.on_first_frame
        {
            announce();
        }

        if self.config.max_frames.is_some() {
            self.samples.push(FrameSample {
                at: start,
                acquire: start - before_acquire,
                update: updated - start,
                upload: uploaded - updated,
                encode: encoded - uploaded,
                present: presented - encoded,
                bytes_uploaded: sync.bytes,
                buffer_writes: sync.writes,
                draw_calls,
            });
        }

        self.frames += 1;
        if self.config.max_frames.is_some_and(|max| self.frames >= max) {
            event_loop.exit();
        } else if animating || self.wants_frame || self.scene.is_dirty() {
            gfx.pacer.schedule(&gfx.window);
        } else {
            gfx.pacer.rest();
        }
    }
}

impl<A: App> ApplicationHandler for Runner<A> {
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
            let mut cx = Cx {
                scene: &mut self.scene,
                view: gfx.view(),
                wants_frame: &mut self.wants_frame,
            };
            self.app.start(&mut cx);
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
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x * WHEEL_LINE, y * WHEEL_LINE),
                    MouseScrollDelta::PixelDelta(delta) => {
                        (delta.x as f32 / scale, delta.y as f32 / scale)
                    }
                };
                self.dispatch(Input::Scroll { dx, dy });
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
