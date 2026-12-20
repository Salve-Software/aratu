use std::cell::RefCell;
use std::rc::Rc;

use aratu_metal::uikit::{Host, TouchPhase};
use aratu_metal::{AdaptiveBackend, FrameClock, LayerBackend, SurfaceBackend, WindowBackend};
use aratu_render::WindowRenderer;
use raw_window_handle::RawWindowHandle;

use crate::session::{Session, Step};
use crate::stats::Report;
use crate::{App, Backend, Config, Error, Input, Pointer, View};

struct State<A> {
    session: Session<A>,
    renderer: Option<Box<dyn WindowRenderer>>,
    clock: Option<FrameClock>,
    view: View,
    touching: bool,
}

impl<A: App> State<A> {
    fn schedule(&self) {
        if let Some(clock) = &self.clock {
            clock.set_running(true);
        }
    }

    fn rest(&self) {
        if let Some(clock) = &self.clock {
            clock.set_running(false);
        }
    }

    fn tick(&mut self) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        match self.session.frame(renderer.as_mut(), self.view) {
            Step::Drawn { more: true } | Step::Retry => self.schedule(),
            Step::Drawn { more: false } | Step::Skipped => self.rest(),
            Step::Finished => {
                println!("{}", self.session.report().to_json());
                std::process::exit(0);
            }
        }
    }
}

fn create_renderer(
    backend: Backend,
    view: RawWindowHandle,
    width: u32,
    height: u32,
) -> Result<Box<dyn WindowRenderer>, aratu_metal::Error> {
    Ok(match backend {
        Backend::Metal => Box::new(WindowBackend::new(view, width, height)?),
        Backend::Surface => Box::new(SurfaceBackend::new(view, width, height)?),
        Backend::Layers => Box::new(LayerBackend::new(view, width, height)?),
        Backend::Auto | Backend::Adaptive | Backend::Wgpu => {
            Box::new(AdaptiveBackend::new(view, width, height)?)
        }
    })
}

struct Shared<A>(Rc<RefCell<State<A>>>);

impl<A: App + 'static> Host for Shared<A> {
    fn attached(&mut self, view: RawWindowHandle, width: u32, height: u32, scale: f32) {
        let state = Rc::clone(&self.0);
        let clock = FrameClock::new(view, move || state.borrow_mut().tick());
        let mut state = self.0.borrow_mut();
        let backend = state.session.config().backend;
        state.renderer = match create_renderer(backend, view, width, height) {
            Ok(renderer) => Some(renderer),
            Err(error) => {
                eprintln!("aratu: {error}");
                std::process::exit(1);
            }
        };
        state.clock = clock;
        state.view = View {
            width: width as f32 / scale,
            height: height as f32 / scale,
            scale,
        };
        let view = state.view;
        state.session.start(view);
        state.schedule();
    }

    fn resized(&mut self, width: u32, height: u32, scale: f32) {
        let mut state = self.0.borrow_mut();
        state.view = View {
            width: width as f32 / scale,
            height: height as f32 / scale,
            scale,
        };
        if let Some(renderer) = state.renderer.as_mut() {
            renderer.resize(width, height);
        }
        let view = state.view;
        state.session.input(view, Input::Resize);
        state.schedule();
    }

    fn touch(&mut self, phase: TouchPhase, x: f32, y: f32) {
        let mut state = self.0.borrow_mut();
        let pointer = Pointer::Touch;
        let input = match phase {
            TouchPhase::Began if !state.touching => Input::Down { x, y, pointer },
            TouchPhase::Moved if state.touching => Input::Move { x, y, pointer },
            TouchPhase::Ended | TouchPhase::Cancelled if state.touching => {
                Input::Up { x, y, pointer }
            }
            _ => return,
        };
        state.touching = matches!(input, Input::Down { .. } | Input::Move { .. });
        let view = state.view;
        if state.session.input(view, input) {
            state.schedule();
        }
    }
}

pub(crate) fn run(config: Config, app: impl App + 'static) -> Result<Report, Error> {
    let state = State {
        session: Session::new(config, app),
        renderer: None,
        clock: None,
        view: View {
            width: 0.0,
            height: 0.0,
            scale: 1.0,
        },
        touching: false,
    };
    aratu_metal::uikit::run(Box::new(Shared(Rc::new(RefCell::new(state)))))
}
